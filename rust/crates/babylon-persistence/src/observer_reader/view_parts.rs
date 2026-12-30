//! The file of a saved full view holds the view in three parts of about the same size, each packed on its own
//! (ADR399). Most of a view is a few long lists that share nothing, so the parts are written, and read, at the same
//! time. A long list goes piece by piece, so that neither its writer nor its reader ever holds the text of it all.

use super::ObserverEconomySnapshot;
use crate::production_observation::{
    self, ProductionEvent, ProductionFreight, ProductionFreightOrderDefinition, ProductionRoute,
    ProductionSite, ProductionStaffingAccount,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::io::{Error as IoError, ErrorKind, Read, Result as IoResult, Write};
use std::mem;
use std::panic;
use std::thread::{self, ScopedJoinHandle};
use zstd::{Decoder, Encoder};

pub(super) const PARTS: usize = 3;
/// Designed: this level packs a national view to about a sixth in three seconds.
const LEVEL: i32 = 3;
/// Designed: the text of this many rows is about five megabytes. A list has up to some 330,000 rows, and so few still
/// pack as well as the whole.
const PIECE: usize = 8_192;

/// What travels between businesses.
#[derive(Default)]
struct Shipments {
    orders: Vec<ProductionFreightOrderDefinition>,
    freight: Vec<ProductionFreight>,
    routes: Vec<ProductionRoute>,
}

/// The businesses themselves.
#[derive(Default)]
struct Workplaces {
    sites: Vec<ProductionSite>,
    staffing: Vec<ProductionStaffingAccount>,
}

fn malformed() -> IoError {
    IoError::from(ErrorKind::InvalidData)
}

fn write_length(out: &mut impl Write, length: usize) -> IoResult<()> {
    let length = u64::try_from(length).map_err(|_| malformed())?;
    out.write_all(&length.to_be_bytes())
}

fn read_length(from: &mut impl Read) -> IoResult<usize> {
    let mut length = [0; 8];
    from.read_exact(&mut length)?;
    usize::try_from(u64::from_be_bytes(length)).map_err(|_| malformed())
}

fn write_text(out: &mut impl Write, value: &impl Serialize) -> IoResult<()> {
    let text = serde_json::to_vec(value)?;
    write_length(out, text.len())?;
    out.write_all(&text)
}

fn read_text<T: DeserializeOwned>(from: &mut impl Read) -> IoResult<T> {
    let mut text = vec![0; read_length(from)?];
    from.read_exact(&mut text)?;
    Ok(serde_json::from_slice(&text)?)
}

/// Write how many rows there are, then the rows in pieces. A piece goes once it's written.
fn write_rows<T: Serialize>(out: &mut impl Write, rows: Vec<T>) -> IoResult<()> {
    write_length(out, rows.len())?;
    let mut rows = rows.into_iter();
    while rows.len() > 0 {
        let piece: Vec<T> = rows.by_ref().take(PIECE).collect();
        write_text(out, &piece)?;
    }
    Ok(())
}

fn read_rows<T: DeserializeOwned>(from: &mut impl Read) -> IoResult<Vec<T>> {
    let count = read_length(from)?;
    let mut rows = Vec::with_capacity(count);
    while rows.len() < count {
        let mut piece: Vec<T> = read_text(from)?;
        if piece.is_empty() || piece.len() > count - rows.len() {
            return Err(malformed());
        }
        rows.append(&mut piece);
    }
    Ok(rows)
}

fn pack(write: impl FnOnce(&mut Encoder<'static, Vec<u8>>) -> IoResult<()>) -> IoResult<Vec<u8>> {
    let mut packed = Encoder::new(Vec::new(), LEVEL)?;
    write(&mut packed)?;
    packed.finish()
}

fn unpack<'a, T>(
    packed: &'a [u8],
    read: impl FnOnce(&mut Decoder<'static, &'a [u8]>) -> IoResult<T>,
) -> IoResult<T> {
    let mut text = Decoder::with_buffer(packed)?;
    production_observation::reading_shared(|| read(&mut text))
}

fn finish<T>(part: ScopedJoinHandle<'_, IoResult<T>>) -> IoResult<T> {
    part.join()
        .unwrap_or_else(|cause| panic::resume_unwind(cause))
}

pub(super) fn write(mut snapshot: ObserverEconomySnapshot) -> IoResult<[Vec<u8>; PARTS]> {
    let (workplaces, shipments, events) =
        snapshot
            .production
            .as_mut()
            .map_or_else(Default::default, |production| {
                let workplaces = Workplaces {
                    sites: mem::take(&mut production.sites),
                    staffing: mem::take(&mut production.staffing_accounts),
                };
                let shipments = Shipments {
                    orders: mem::take(&mut production.freight_order_definitions),
                    freight: mem::take(&mut production.freight),
                    routes: mem::take(&mut production.routes),
                };
                (workplaces, shipments, mem::take(&mut production.events))
            });
    thread::scope(|scope| {
        let shipments = scope.spawn(|| {
            pack(|out| {
                write_rows(out, shipments.orders)?;
                write_rows(out, shipments.freight)?;
                write_rows(out, shipments.routes)
            })
        });
        let events = scope.spawn(|| pack(|out| write_rows(out, events)));
        let rest = pack(|out| {
            write_rows(out, workplaces.sites)?;
            write_rows(out, workplaces.staffing)?;
            write_text(out, &snapshot)
        });
        Ok([rest?, finish(shipments)?, finish(events)?])
    })
}

pub(super) fn read(parts: [&[u8]; PARTS]) -> IoResult<ObserverEconomySnapshot> {
    let [rest, shipments, events] = parts;
    let ((workplaces, mut snapshot), shipments, events) = thread::scope(|scope| {
        let shipments = scope.spawn(|| {
            unpack(shipments, |text| {
                Ok(Shipments {
                    orders: read_rows(text)?,
                    freight: read_rows(text)?,
                    routes: read_rows(text)?,
                })
            })
        });
        let events = scope.spawn(|| unpack(events, |text| read_rows::<ProductionEvent>(text)));
        let rest = unpack(rest, |text| {
            let workplaces = Workplaces {
                sites: read_rows(text)?,
                staffing: read_rows(text)?,
            };
            Ok((workplaces, read_text::<ObserverEconomySnapshot>(text)?))
        });
        IoResult::Ok((rest?, finish(shipments)?, finish(events)?))
    })?;
    if let Some(production) = &mut snapshot.production {
        production.sites = workplaces.sites;
        production.staffing_accounts = workplaces.staffing;
        production.freight_order_definitions = shipments.orders;
        production.freight = shipments.freight;
        production.routes = shipments.routes;
        production.events = events;
    }
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_longer_than_a_piece_reads_back_as_it_was() {
        for length in [0, 1, PIECE - 1, PIECE, PIECE + 1, 2 * PIECE + 3] {
            let rows: Vec<usize> = (0..length).collect();
            let mut text = Vec::new();
            write_rows(&mut text, rows.clone()).expect("the list is written");
            let mut left = text.as_slice();
            assert_eq!(read_rows::<usize>(&mut left).expect("the list reads"), rows);
            assert!(left.is_empty());
        }
    }

    #[test]
    fn a_list_with_another_number_of_rows_than_it_says_is_refused() {
        let written = |count: usize, pieces: &[&[u8]]| {
            let mut text = Vec::new();
            write_length(&mut text, count).expect("a length");
            for piece in pieces {
                write_text(&mut text, piece).expect("a piece");
            }
            read_rows::<u8>(&mut text.as_slice()).map_err(|error| error.kind())
        };
        assert_eq!(written(3, &[&[1, 2], &[3]]), Ok(vec![1, 2, 3]));
        assert_eq!(written(2, &[&[1, 2, 3]]), Err(ErrorKind::InvalidData));
        assert_eq!(written(2, &[&[1], &[]]), Err(ErrorKind::InvalidData));
        assert_eq!(written(2, &[&[1]]), Err(ErrorKind::UnexpectedEof));
    }
}
