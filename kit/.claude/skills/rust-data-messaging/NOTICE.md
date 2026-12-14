# Notice: `rust-data-messaging`

## What was consulted

**The maintainer's master guideline** ("Systems programming ecosystem mapping"), item 15
(parsers, DSLs and wire codecs), Part V (messaging, event streaming and workflow
orchestration) and Part VIII (data, time-series, caching and database design), Rust column.
It supplied the list of topics, tools and crates. Every name on it was treated as a claim
and checked; the ones that did not hold are listed in the log named below. The guideline's
entries for one cloud vendor's messaging services were left out, as the kit carries no
integration for that vendor.

**No skill pack was used.** The task named no skill-pack skill for this subject.

**Books**, read for topics, pitfalls and the order of ideas only:

| Title (as in the supplied file name) | Author and publisher shown in the text |
|---|---|
| Rust_Web_Programming | Maxwell Flitton, "Rust Web Programming", third edition, Packt Publishing, copyright 2026 (chapters on PostgreSQL, caching with Redis, and queuing) |
| Rust_Web_Development | Karuna Murti, "Rust Web Development with Rocket", Packt Publishing, copyright 2022 (database, message passing and scaling sections) |
| Rust_Cookbook | Vigneshwer Dhinakaran, "Rust Cookbook", Packt Publishing, copyright 2017 (the MongoDB recipes) |
| Design_Patterns_and_Best_Practices_in_Rust | Evan Williams, "Design Patterns and Best Practices in Rust", Packt Publishing, copyright 2026 (chapter 9, the publish/subscribe service) |
| Programming_Rust | Jim Blandy and Jason Orendorff, "Programming Rust", O'Reilly Media, copyright 2018 (the serde passages) |

**No sentence, table, listing or figure from any book is copied into this skill.** All text is
original, and all code was written for this skill and compiled as described below.

## Papers and specifications

The caching file describes, in its own words, the algorithms of these papers and cites them:
Einziger, Friedman and Manes, "TinyLFU: A Highly Efficient Cache Admission Policy"
(arXiv 1512.00727); Vattani, Chierichetti and Lowenstein, "Optimal Probabilistic Cache
Stampede Prevention" (PVLDB 8(8), 2015); "FIFO queues are all you need for cache eviction"
(SOSP 2023); Zhang, Yang, Yue, Vigfusson and Rashmi, "SIEVE is Simpler than LRU" (NSDI
2024). The XFetch condition is given as a formula; the paper's pseudocode is not
reproduced. Configuration names, defaults and short quoted phrases come from the projects'
own documentation (librdkafka, Apache Kafka, libzmq, RabbitMQ, NATS, Redis, Valkey,
PostgreSQL, RocksDB, LMDB, Cassandra, ClickHouse, TimescaleDB, InfluxDB) and are attributed
where they appear.

## What decided the content

Primary documentation, fetched on 2026-11-30: the serde book; docs.rs and the README and
repository of every crate at the version named in each file; the crates.io API for
versions, dates, licences and MSRVs; the documentation of each system named above; the
Rust standard library source at tag 1.100.1; the Cargo Book; the RustSec advisory database.
Where a book or the guideline disagreed with those sources, the primary source was
followed. The disagreements are listed in `docs/reviews/rust/rust-data-messaging.md` in the
kit's repository.

## How it was verified

Five Rust programs: four built and run on the Rust Playground (stable 1.100.1, edition
2024), one compiled there as a library because it needs a PostgreSQL server. All are clean
under Clippy and unchanged by rustfmt; the two with `unsafe` are clean under Miri with
Stacked Borrows and with Tree Borrows. Crates not available on the Playground were not
compiled; their calls were checked on docs.rs. Shell commands, SQL and server settings were
checked against their documentation and not executed. On 2026-12-07 all five were run
again in the same modes with the same results, and versions and quotations were re-checked.
Counts and results are in the log named above.
