# Notice

This skill was written from scratch for Brainiac on 2026-11-30. Its statements come from primary
documentation, listed at the end of each reference file, and from programs written for it and run
on GCC and Clang, four of them also on MSVC. No sentence, table, listing or figure was copied from
any of the works below.

## Books consulted

Supplied by the maintainer as plain text. They were used as topic checklists. Every fact that
appears in the skill was then taken from primary documentation or produced by a program in the
skill.

| Title (as in the supplied file name) | Author and publisher, as shown in the text | What was read |
|---|---|---|
| C++ Software Architecture (Software Architecture with C++) | Adrian Ostrowski and Piotr Gaczkowski; Packt Publishing, 2021 | chapter 4 (queue-based load leveling, back pressure, caching and its update strategies), chapter 12 ("Messaging and streaming", low-overhead and brokered messaging systems: MQTT, ZeroMQ, RabbitMQ, Kafka), chapter 13 (Memcached and Redis) |
| C++ Boost Libraries (Learning Boost C++ Libraries) | Arindam Mukherjee; Packt Publishing, 2015 | chapter 5 (Boost Container, flat containers, Boost Unordered), chapter 6 (Multi-index containers), the table of contents of chapter 7 (Spirit Qi parsers) |
| C++ For Financial Engineers (Introduction to C++ for Financial Engineers) | Daniel J. Duffy; John Wiley & Sons, 2006 | the table of contents and a search of the text; its only related content is converting values to strings with string streams for transfer to a database (section 2.8) |
| C++ High Performance (C++ High Performance, Second Edition) | Björn Andrist and Viktor Sehr; Packt Publishing, 2020 | chapter 4 (hash tables, separate chaining, hash and equality functions, cache-friendly layout) |

## Skill pack consulted

`low-level-dev-skills` (MIT, "Copyright (c) 2026 chessMan"), folder
`low-level-programming/interpreters`, used only for the structure of a dispatch loop (state
switch, dispatch cost, how to profile it). No text or code from it is reproduced; the errors found
in it are recorded in the kit's review log for this skill.

## Third-party code used for testing only

The hiredis example was built and run together with the sources of hiredis 1.5.1
(github.com/redis/hiredis, BSD 3-clause, including its vendored `ffc.h`, MIT), and the LMDB example
with the sources of LMDB 0.9.36 (github.com/LMDB/lmdb, OpenLDAP Public License 2.8). The librdkafka,
cppzmq, RocksDB and libpq examples were compiled against those projects' headers (librdkafka 2.16.0,
BSD 2-clause; libzmq 4.3.5, MPL-2.0, and cppzmq 4.11.0, MIT; RocksDB 11.13.2, GPLv2 or Apache 2.0;
PostgreSQL 19 `libpq-fe.h`, PostgreSQL Licence). The simdjson example was compiled against
simdjson 5.0.2 as provided by Compiler Explorer (on GCC, Clang and MSVC). None of that code is
included in the kit.

The cache example contains MurmurHash3's 64-bit finalizer (`fmix64`), whose author placed it in
the public domain (github.com/aappleby/smhasher); the attribution is in the code.

## What differs from those inputs

- Every example is a complete program written for the skill; the six that could run were compiled
  without warnings on GCC 16.2 and Clang 23.1 and run, under sanitizers as stated next to each.
- Library interfaces are described from their current headers and manuals: librdkafka 2.16.0 rather
  than older C++ wrappers, cppzmq's `send_result_t` and socket options rather than the raw C calls
  of older bindings, RocksDB 11's `std::unique_ptr` `DB::Open`, PostgreSQL 17 and later libpq modes.
- Where the books describe messaging systems and caching in general terms, the skill states each
  system's documented guarantees (delivery semantics, high-water-mark behaviour, durability per
  setting) and the measurement that decides between them.
- No speed-up or latency figure from the inputs is repeated.
