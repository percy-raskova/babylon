//! The file of a saved full view holds the view in three parts of about the same size, each packed on its own
//! (ADR399). Most of a view is a few long lists that share nothing, so the parts are written, and read, at the same
//! time.

use super::ObserverEconomySnapshot;
use crate::production_observation::{
    self, ProductionEvent, ProductionFreight, ProductionFreightOrderDefinition, ProductionRoute,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io::{BufWriter, Result as IoResult};
use std::mem;
use std::panic;
use std::thread::{self, ScopedJoinHandle};
use zstd::Encoder;

pub(super) const PARTS: usize = 3;
/// Designed: this level packs a national view to about a sixth in three seconds.
const LEVEL: i32 = 3;

/// What travels between businesses.
#[derive(Serialize, Deserialize)]
struct Shipments {
    orders: Vec<ProductionFreightOrderDefinition>,
    freight: Vec<ProductionFreight>,
    routes: Vec<ProductionRoute>,
}

fn pack(part: &impl Serialize) -> IoResult<Vec<u8>> {
    let mut packed = Encoder::new(Vec::new(), LEVEL)?;
    serde_json::to_writer(BufWriter::new(&mut packed), part)?;
    packed.finish()
}

fn unpack<T: DeserializeOwned>(packed: &[u8]) -> IoResult<T> {
    let text = zstd::decode_all(packed)?;
    Ok(production_observation::reading_shared(|| {
        serde_json::from_slice(&text)
    })?)
}

fn finish<T>(part: ScopedJoinHandle<'_, IoResult<T>>) -> IoResult<T> {
    part.join()
        .unwrap_or_else(|cause| panic::resume_unwind(cause))
}

pub(super) fn write(mut snapshot: ObserverEconomySnapshot) -> IoResult<[Vec<u8>; PARTS]> {
    let (shipments, events) = snapshot.production.as_mut().map_or_else(
        || {
            let none = Shipments {
                orders: Vec::new(),
                freight: Vec::new(),
                routes: Vec::new(),
            };
            (none, Vec::new())
        },
        |production| {
            let shipments = Shipments {
                orders: mem::take(&mut production.freight_order_definitions),
                freight: mem::take(&mut production.freight),
                routes: mem::take(&mut production.routes),
            };
            (shipments, mem::take(&mut production.events))
        },
    );
    thread::scope(|scope| {
        let shipments = scope.spawn(|| pack(&shipments));
        let events = scope.spawn(|| pack(&events));
        let rest = pack(&snapshot);
        Ok([rest?, finish(shipments)?, finish(events)?])
    })
}

pub(super) fn read(parts: [&[u8]; PARTS]) -> IoResult<ObserverEconomySnapshot> {
    let [rest, shipments, events] = parts;
    let (snapshot, shipments, events) = thread::scope(|scope| {
        let shipments = scope.spawn(|| unpack::<Shipments>(shipments));
        let events = scope.spawn(|| unpack::<Vec<ProductionEvent>>(events));
        let rest = unpack::<ObserverEconomySnapshot>(rest);
        IoResult::Ok((rest?, finish(shipments)?, finish(events)?))
    })?;
    let mut snapshot = snapshot;
    if let Some(production) = &mut snapshot.production {
        production.freight_order_definitions = shipments.orders;
        production.freight = shipments.freight;
        production.routes = shipments.routes;
        production.events = events;
    }
    Ok(snapshot)
}
