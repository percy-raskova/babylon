INSERT INTO babylon_state.labor_movement_block_v1
    (campaign_id,resolve_tick,block_ordinal,slots,source_node,destination_node,receipt_family,receipt_ordinal,quantity,recorded_micro_hours,unknown_opening)
SELECT $1::uuid,$2::bigint,r.ordinal/128,array_agg((r.ordinal%128)::smallint ORDER BY r.ordinal),
       array_agg(r.source_node ORDER BY r.ordinal),
       array_agg(r.destination_node ORDER BY r.ordinal),
       array_agg(r.receipt_family ORDER BY r.ordinal),
       array_agg(r.receipt_ordinal ORDER BY r.ordinal),
       array_agg(r.quantity::numeric ORDER BY r.ordinal),
       array_agg(r.recorded_micro_hours::numeric ORDER BY r.ordinal),
       array_agg(r.unknown_opening ORDER BY r.ordinal)
FROM unnest($3::bigint[],$4::bigint[],$5::bigint[],$6::text[],$7::bigint[],$8::text[],$9::text[],$10::boolean[])
    AS r(ordinal,source_node,destination_node,receipt_family,receipt_ordinal,quantity,recorded_micro_hours,unknown_opening)
GROUP BY 1,2,3 ORDER BY 1,2,3
