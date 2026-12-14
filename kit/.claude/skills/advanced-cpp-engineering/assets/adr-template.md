# ADR-NNN: <decision title>

- **Status**: proposed | accepted | superseded by ADR-XXX
- **Date**: YYYY-MM-DD
- **Deciders**: <names/roles>
- **One-way door?**: yes/no - if yes, why it is expensive to reverse

## Context and forces

The situation and the drivers that make this a decision: load/latency numbers, team constraints,
platform/toolchain, compliance, deadlines. State the forces as measurables where possible.

## Options considered

For each option: one-paragraph description, then costs/benefits against the forces above.
Include the boring option explicitly (it must lose on the record, not by omission).

1. **Option A** - ...
2. **Option B** - ...
3. **Do nothing / boring default** - ...

## Decision

The choice, in one sentence, with the deciding force named.

## Consequences

- Positive: ...
- Negative / debt accepted: ...
- Invariants this creates (what future code must now respect - e.g., "no STL types cross libfoo's
  ABI", "all events dedup by event_id", "hot path allocates nothing after init")
- Revisit trigger: the measurement or event that reopens this decision

## C++-specific one-way doors to check before accepting

- [ ] Error-handling regime for this layer (exceptions / expected / status)
- [ ] Ownership model of the objects involved
- [ ] Threading model touched (who owns what, which queues)
- [ ] Allocation strategy on affected paths
- [ ] ABI surface changed or created (exported layout, STL in signatures)
- [ ] Wire contract changed (proto tags, compatibility both directions)
- [ ] Optimization domain broken (hot path now crosses .so/virtual boundary?)
