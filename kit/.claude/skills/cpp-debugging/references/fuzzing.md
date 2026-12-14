# Fuzzing C++: targets, engines, corpus and triage

Coverage-guided fuzzing as a debugging and testing tool: how to write a target that finds real
defects, how to run it with libFuzzer, AFL++ and the other engines, and what to do with a finding.
The short introduction and the CMake wiring are in
`.claude/skills/cpp-testing/references/coverage-sanitizers-fuzzing.md`; this file goes deeper.
Checked on 2026-11-27 (sources at the end). The two fuzz targets were compiled without warnings as
ordinary programs on GCC 16.2, Clang 23.1 (both standard libraries) and MSVC 19.51, and built and
run as fuzzers with Clang 23.1 `-fsanitize=fuzzer,address,undefined` on Compiler Explorer. AFL++,
honggfuzz, FuzzTest and OSS-Fuzz commands were **not executed here**.

## 1. What a fuzzer does and what it needs from you

A coverage-guided fuzzer runs a function on an input, observes which code the input reached
(through compiler instrumentation), keeps inputs that reach something new in a corpus, and mutates
corpus entries to make the next inputs. It reports an input when the process crashes, a sanitizer
reports, an assertion fails, or a time or memory limit is exceeded.

So a fuzzer finds only what **something in the process detects**. That gives the three things that
decide its value:

1. **The sanitizers in the build.** Without ASan, an out-of-bounds read that stays inside mapped
   memory is silent. Fuzz with `address,undefined` at least; separately with `memory` where an
   instrumented library stack exists.
2. **The properties the target checks.** A parser that never crashes can still be wrong. Assert
   what must hold: round trips, agreement with a reference implementation, invariants of the
   result (section 3).
3. **Reachability.** Checksums, magic numbers, length fields and compression stop mutated inputs
   at the door. Seeds, dictionaries and structure-aware targets get them through (section 5).

What belongs under a fuzzer in a low-latency code base: every decoder of bytes that arrive from
outside the process (market data and order-entry protocols, configuration, recovery files,
inter-process messages), every state machine driven by external events (session layers, order
books fed by add/modify/cancel sequences), and every hand-written container or allocator, tested
against a simple model.

## 2. Engines and their state

| Engine | State on 2026-11-27 | Notes |
|---|---|---|
| libFuzzer (`-fsanitize=fuzzer`, part of Clang) | maintenance: its documentation says the original authors "have stopped active work on it" and moved to Centipede; it is "still fully supported in that important bugs will get fixed", with no major new features | in-process, one target function; the de facto interface (`LLVMFuzzerTestOneInput`) that the other engines also accept. Not available in GCC |
| AFL++ (5.03c) | actively developed | forks a process per run or per batch of runs (persistent mode); many instrumentation and mutation options (CMPLOG, LTO mode); compiles libFuzzer-style targets with `afl-clang-fast++ -fsanitize=fuzzer` |
| honggfuzz | repository active (last push 2026-09); the latest numbered tag is 2.6 | multi-process and multi-threaded; software and hardware (Intel BTS/PT) feedback; also runs libFuzzer-style targets |
| FuzzTest (Google; release 2026-06-29) | actively developed; describes itself as "the successor of previously used fuzzing tools, such as libFuzzer" | property-based tests with typed inputs (`FUZZ_TEST`) run under a coverage-guided engine; Centipede was merged into it; integrates with GoogleTest |
| MSVC `/fsanitize=fuzzer` | "experimental support for LibFuzzer" (Microsoft), Visual Studio 2022 17.0 and later | pass `/fsanitize=fuzzer` and `/fsanitize=address` separately |
| OSS-Fuzz | Google's continuous fuzzing service for open-source projects | runs libFuzzer, AFL++, honggfuzz and Centipede builds of the same targets; only for projects it accepts |

Writing targets against `LLVMFuzzerTestOneInput` keeps every engine available. Choose the engine
per campaign, not per code base.

## 3. A complete target

The code under test is a tag-value message parser that does not allocate. The target checks four
properties, not only "does not crash".

<!-- test: clang | -O1 -g -fsanitize=fuzzer,address,undefined -fno-sanitize-recover=all -DBUILD_FUZZER | args -runs=50000 -seed=1 -max_len=256 | expect /Done 50000 runs/ | exit 0 -->
<!-- test: libcxx | -O1 -g -fsanitize=fuzzer,address,undefined -fno-sanitize-recover=all -DBUILD_FUZZER | args -runs=50000 -seed=1 -max_len=256 | expect /Done 50000 runs/ | exit 0 -->
<!-- test: clang | -O1 -g -fsanitize=fuzzer,address,undefined -fno-sanitize-recover=all -DBUILD_FUZZER -DPLANT_DEFECT | args -runs=3000000 -seed=1 -max_len=32 | expect /AddressSanitizer: stack-buffer-overflow[\s\S]*Test unit written to/ | exit nonzero -->
<!-- test: gcc | -O1 -g -fsanitize=address,undefined | exit 0 -->
```cpp
// C++20
// Parser for messages of the form "tag=value;tag=value;" and a fuzz target for it.
//   fuzzer:      clang++ -std=c++20 -O1 -g -fsanitize=fuzzer,address,undefined -DBUILD_FUZZER
//   regression:  any compiler, no macro: main() replays fixed inputs through the same function
#include <array>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <optional>
#include <string>
#include <string_view>

namespace wire {

struct Field {
    std::uint32_t tag = 0;
    std::string_view value;  // points into the input
};

class Message {
public:
    static constexpr std::size_t max_fields = 16;

    [[nodiscard]] bool add(Field field) {
        if (count_ == max_fields) return false;
        fields_[count_++] = field;
        return true;
    }
    [[nodiscard]] std::size_t size() const { return count_; }
    [[nodiscard]] const Field& operator[](std::size_t index) const { return fields_[index]; }

private:
    std::array<Field, max_fields> fields_{};
    std::size_t count_ = 0;
};

// Returns the message, or nothing when the text is malformed. Never reads outside `text`.
[[nodiscard]] inline std::optional<Message> parse(std::string_view text) {
    Message message;
    while (!text.empty()) {
        std::uint32_t tag = 0;
        std::size_t digits = 0;
        while (digits < text.size() && text[digits] >= '0' && text[digits] <= '9') {
            if (digits == 9) return std::nullopt;  // at most nine digits: cannot overflow 32 bits
            tag = tag * 10 + static_cast<std::uint32_t>(text[digits] - '0');
            ++digits;
        }
        if (digits == 0 || digits == text.size() || text[digits] != '=') return std::nullopt;
        text.remove_prefix(digits + 1);
        const std::size_t end = text.find(';');
        if (end == std::string_view::npos) return std::nullopt;
        if (!message.add(Field{tag, text.substr(0, end)})) return std::nullopt;
        text.remove_prefix(end + 1);
    }
    return message;
}

// Copies the value of the first field with tag 55 into a fixed buffer. Returns its length.
[[nodiscard]] inline std::size_t copy_symbol(const Message& message, std::array<char, 8>& symbol) {
    for (std::size_t i = 0; i < message.size(); ++i) {
        if (message[i].tag != 55) continue;
        const std::string_view value = message[i].value;
#if !defined(PLANT_DEFECT)
        if (value.size() > symbol.size()) return 0;
#endif
        std::memcpy(symbol.data(), value.data(), value.size());
        return value.size();
    }
    return 0;
}

[[nodiscard]] inline std::string serialise(const Message& message) {
    std::string text;
    for (std::size_t i = 0; i < message.size(); ++i) {
        text += std::to_string(message[i].tag);
        text += '=';
        text += message[i].value;
        text += ';';
    }
    return text;
}

}  // namespace wire

namespace {

void require(bool condition, const char* what) {
    if (!condition) {
        std::fprintf(stderr, "property violated: %s\n", what);
        std::abort();  // the fuzzer saves the input that got here
    }
}

// One input, all properties. Used by the fuzzer and by the regression main below.
void check_one(std::string_view input) {
    const std::optional<wire::Message> first = wire::parse(input);
    if (!first) return;  // rejecting is fine; crashing or misparsing is not

    // 1. Every value lies inside the input.
    for (std::size_t i = 0; i < first->size(); ++i) {
        const std::string_view value = (*first)[i].value;
        require(value.data() >= input.data() &&
                    value.data() + value.size() <= input.data() + input.size(),
                "value view inside input");
    }

    // 2. Round trip: what was parsed can be written and parsed again to the same fields.
    const std::string text = wire::serialise(*first);
    const std::optional<wire::Message> second = wire::parse(text);
    require(second.has_value(), "serialised form parses");
    require(second->size() == first->size(), "same number of fields");
    for (std::size_t i = 0; i < first->size(); ++i) {
        require((*second)[i].tag == (*first)[i].tag, "same tag");
        require((*second)[i].value == (*first)[i].value, "same value");
    }

    // 3. The canonical form is a fixed point.
    require(wire::serialise(*second) == text, "canonical form is stable");

    // 4. Code that consumes the message stays in bounds (checked by AddressSanitizer).
    //    The copy is read back: a buffer that is never read can be optimised away, check and all.
    std::array<char, 8> symbol{};
    const std::size_t length = wire::copy_symbol(*first, symbol);
    require(length <= symbol.size(), "symbol fits");
    for (std::size_t i = 0; i < length; ++i) require(symbol[i] != ';', "no separator inside a value");
}

}  // namespace

#if defined(BUILD_FUZZER)
extern "C" int LLVMFuzzerTestOneInput(const std::uint8_t* data, std::size_t size) {
    // The engine owns the bytes. They are not terminated and data may be null when size is 0.
    const std::string_view input(size == 0 ? "" : reinterpret_cast<const char*>(data), size);
    check_one(input);
    return 0;
}
#else
int main() {
    // The corpus in miniature: valid, empty, malformed and boundary inputs, run in every test build.
    for (const std::string_view input :
         {std::string_view{"35=D;55=EURUSD;44=1.0842;"}, std::string_view{""}, std::string_view{"35"},
          std::string_view{"=x;"}, std::string_view{"007=a;"}, std::string_view{"4294967296=x;"},
          std::string_view{"1=;2=;"}, std::string_view{"55=ABCDEFGHIJ;"}}) {
        check_one(input);
    }
    std::puts("all properties hold on the fixed inputs");
    return 0;
}
#endif
```

Results on Compiler Explorer with Clang 23.1 (libstdc++ 15 and libc++ 23):

- as a fuzzer, 50000 runs with `-max_len=256` end with "Done 50000 runs" and no finding;
- with `-DPLANT_DEFECT` (the length check in `copy_symbol` removed) and `-max_len=32`, seeds 1 and
  2 both stop within the service's time limit with `ERROR: AddressSanitizer:
  stack-buffer-overflow` in `wire::copy_symbol`, print the input, and write it to a file named
  `crash-<sha1>` ("Test unit written to ./crash-..."). With `-max_len=256` the same defect was not
  reached before the time limit: shorter inputs mean more executions and fewer wasted bytes;
- without the macros it is an ordinary test program on GCC, Clang and MSVC, and passes under ASan
  and UBSan with GCC 16.2. That build keeps the fixed inputs running where no fuzzer is available.

The fuzzer found the planted defect without a dictionary: it has to produce `55=` followed by more
than eight bytes and a `;`. Comparison tracing (on by default with `-fsanitize=fuzzer`, per the
libFuzzer documentation) is what makes the constant 55 discoverable.

A first version of property 4 copied the symbol and never read it. The optimiser then removed the
`memcpy` as a dead store, AddressSanitizer saw no overflow, and only the explicit `require` on the
length caught the defect. A check on memory that nothing reads can vanish; make the target use what
it computes.

### Rules for a target

- **Deterministic.** Same bytes, same behaviour: no clock, no random numbers, no global state
  carried from one call to the next. libFuzzer's documentation proposes the macro
  `FUZZING_BUILD_MODE_UNSAFE_FOR_PRODUCTION` for disabling such things in a fuzzing build.
  A non-deterministic target produces findings that do not reproduce and coverage that flickers.
- **Fast and small.** Thousands of executions per second per core is normal for a parser. No
  logging, no file or network I/O, no thread creation per call. Bound the work with `-max_len`
  and by rejecting oversized inputs early.
- **No leaks and no growth across calls**: libFuzzer checks for leaks during the run
  (`-detect_leaks=1`) and has a memory limit (`-rss_limit_mb`, default 2048).
- **Return 0.** libFuzzer reserves other values; `-1` means "do not add this input to the corpus",
  which is useful for inputs the parser rejects when the corpus should hold only valid messages.
- **Do not hide findings.** No catch-all around the call; an exception that the API documents is
  caught specifically and treated as a rejection; anything else is a finding.
- **Expected `abort`s are findings too**, so do not `assert` on input validity inside the code
  under test: reject and return an error (`.claude/rules/cpp/error-handling.md`).
- **One target per entry point.** A target that switches on the first byte between ten parsers
  explores each ten times slower and mixes their corpora.
- **Keep targets building in CI** by compiling them in every configuration, as the regression
  `main` above does. A target that no longer compiles finds nothing.

## 4. Running libFuzzer

```bash
# not executed here except as stated above; options from the LLVM 23.1 libFuzzer documentation
clang++ -std=c++20 -O1 -g -fsanitize=fuzzer,address,undefined -fno-sanitize-recover=all \
        -DBUILD_FUZZER parser_fuzz.cpp -o parser_fuzz
mkdir -p corpus && cp tests/messages/* corpus/      # seeds: real, small, varied inputs
./parser_fuzz corpus/ -max_len=4096 -dict=fix.dict -max_total_time=600
./parser_fuzz corpus/ -fork=8 -ignore_crashes=1     # eight processes, keep going after findings
./parser_fuzz crash-0f3a...                         # replay one input: this is the reproduction
./parser_fuzz -minimize_crash=1 -runs=100000 crash-0f3a...   # shrink it
./parser_fuzz -merge=1 corpus_min/ corpus/          # keep only inputs that add coverage
```

| Option | Default | Use |
|---|---|---|
| `-max_len` | 0: guessed from the corpus (4096 when there is none) | the largest input generated; smaller is faster |
| `-timeout` | 1200 s | an input slower than this is reported as `timeout-<sha1>`; set it to a small multiple of the worst legitimate case |
| `-rss_limit_mb` | 2048 | memory limit; an excess is reported as `oom-<sha1>` |
| `-max_total_time`, `-runs` | 0, -1: unlimited | bound a CI run |
| `-dict=file` | none | tokens of the format (section 5) |
| `-seed=N` | 0: chosen at random | makes a run repeatable, together with the same corpus and a single process |
| `-fork=N` | off | "experimental" in the documentation; crash-, timeout- and out-of-memory-resistant fuzzing in N child processes; planned to replace `-jobs` and `-workers` |
| `-jobs=N`, `-workers=N` | 0; half the cores | N independent runs, each logging to `fuzz-<n>.log` |
| `-use_value_profile=1` | 0 | treats new values in comparisons as coverage; finds multi-byte constants at the cost of a larger corpus |
| `-artifact_prefix=dir/` | empty | where finding files are written |
| `-error_exitcode`, `-timeout_exitcode` | 77, 70 | exit status for findings reported by libFuzzer itself and for timeouts; a sanitizer report exits with the sanitizer's own status. The 70 is from `FuzzerFlags.def` (release/23.x) and was measured on Clang 23.1 (a target slower than `-timeout=1` exited with 70); the 23.1 documentation page gives 77 for both, which the run contradicts |
| `-print_final_stats=1` | 0 | executions and coverage at exit |

Reading the output: each `NEW` line is an input added to the corpus; `cov` is the number of covered
code edges, `ft` of features (a finer signal), `corp` the corpus size, `exec/s` the speed, `lim`
the current length limit. When `cov` has not moved for a long time the fuzzer is stuck: look at
which code is not reached (build the target with source-based coverage and run the corpus through
it, as in `.claude/skills/cpp-testing/references/coverage-sanitizers-fuzzing.md`), then add seeds,
a dictionary or structure.

## 5. Getting past the door: seeds, dictionaries, structure

**Seeds.** A corpus of real inputs, one feature each, as small as possible. Capture them from
tests and from production traffic (scrubbed of anything confidential). A good seed set is worth
more than CPU time.

**Dictionaries.** A text file of tokens the mutator may insert, one per line, in AFL's format:

```text
# fix.dict -- quoted strings; \xNN for bytes
"35="
"55="
"8=FIX.4.4"
"\x01"
```

libFuzzer (`-dict=`) describes its dictionary syntax as similar to the one AFL uses for `-x`.

**Structure-aware targets.** When the format has checksums, lengths or nesting, bytes mutated at
random are rejected early. Three techniques, in increasing power:

1. *Fix up in the target*: compute and patch the checksum before parsing, or build with the
   verification disabled under `FUZZING_BUILD_MODE_UNSAFE_FOR_PRODUCTION`. Then also fuzz the
   verification separately.
2. *Decode the bytes into a sequence of typed operations* with `FuzzedDataProvider` (a header that
   ships with Clang: `<fuzzer/FuzzedDataProvider.h>`). This is the way to fuzz a stateful
   component: the input becomes a script of API calls, checked against a simple model.
3. *Custom mutators*: `LLVMFuzzerCustomMutator` lets the target define how an input is mutated
   (parse, change a field, serialise, fix the checksum); `libprotobuf-mutator` does this for
   inputs described by a protobuf schema.

A stateful target against a model. The code under test is a price-level book with fixed capacity;
the model is a `std::map`.

<!-- test: clang | -O1 -g -fsanitize=fuzzer,address,undefined -fno-sanitize-recover=all -DBUILD_FUZZER | args -runs=20000 -seed=1 -max_len=512 | expect /Done 20000 runs/ | exit 0 -->
<!-- test: clang | -O1 -g -fsanitize=fuzzer,address,undefined -fno-sanitize-recover=all -DBUILD_FUZZER -DPLANT_DEFECT | args -runs=200000 -seed=1 -max_len=512 | expect /property violated: same price at each rank/ | exit nonzero -->
```cpp
// C++20
// Model-based fuzzing of a stateful component: the input is decoded into add and remove
// operations, applied to the book and to a std::map, and the two are compared after each step.
#include <algorithm>
#include <array>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <map>

namespace book {

// Bid side: price levels kept sorted, best (highest) first, in a fixed array.
class Levels {
public:
    static constexpr std::size_t capacity = 8;
    struct Level {
        std::int32_t price = 0;
        std::int32_t quantity = 0;
    };

    // Adds quantity at a price. Returns false when a new level does not fit.
    [[nodiscard]] bool add(std::int32_t price, std::int32_t quantity) {
        const auto end = levels_.begin() + static_cast<std::ptrdiff_t>(size_);
        const auto position = std::lower_bound(levels_.begin(), end, price,
                                               [](const Level& level, std::int32_t p) { return level.price > p; });
        if (position != end && position->price == price) {
            position->quantity += quantity;
            return true;
        }
        if (size_ == capacity) return false;
        std::move_backward(position, end, end + 1);
        *position = Level{price, quantity};
        ++size_;
        return true;
    }

    // Removes the level at a price. Returns false when there is none.
    [[nodiscard]] bool remove(std::int32_t price) {
        const auto end = levels_.begin() + static_cast<std::ptrdiff_t>(size_);
        const auto position = std::find_if(levels_.begin(), end,
                                           [price](const Level& level) { return level.price == price; });
        if (position == end) return false;
#if defined(PLANT_DEFECT)
        std::move(position + 1, end - 1, position);  // one element too few
#else
        std::move(position + 1, end, position);
#endif
        --size_;
        return true;
    }

    [[nodiscard]] std::size_t size() const { return size_; }
    [[nodiscard]] const Level& operator[](std::size_t index) const { return levels_[index]; }

private:
    std::array<Level, capacity> levels_{};
    std::size_t size_ = 0;
};

}  // namespace book

namespace {

void require(bool condition, const char* what) {
    if (!condition) {
        std::fprintf(stderr, "property violated: %s\n", what);
        std::abort();
    }
}

void compare(const book::Levels& levels, const std::map<std::int32_t, std::int32_t, std::greater<>>& model) {
    require(levels.size() == model.size(), "same number of levels");
    std::size_t index = 0;
    for (const auto& [price, quantity] : model) {
        require(levels[index].price == price, "same price at each rank");
        require(levels[index].quantity == quantity, "same quantity at each rank");
        ++index;
    }
}

// Two bytes per operation: the first selects the operation and a price, the second a quantity.
void run_script(const std::uint8_t* data, std::size_t size) {
    book::Levels levels;
    std::map<std::int32_t, std::int32_t, std::greater<>> model;
    for (std::size_t i = 0; i + 1 < size; i += 2) {
        const bool is_add = (data[i] & 0x80U) == 0;
        const std::int32_t price = 100 + (data[i] & 0x0FU);  // 16 prices, capacity 8: the full case is reached
        const std::int32_t quantity = 1 + data[i + 1];
        if (is_add) {
            const bool known = model.contains(price);
            const bool fits = known || model.size() < book::Levels::capacity;
            require(levels.add(price, quantity) == fits, "add reports capacity correctly");
            if (fits) model[price] += quantity;
        } else {
            require(levels.remove(price) == (model.erase(price) == 1), "remove reports presence correctly");
        }
        compare(levels, model);
    }
}

}  // namespace

#if defined(BUILD_FUZZER)
extern "C" int LLVMFuzzerTestOneInput(const std::uint8_t* data, std::size_t size) {
    run_script(data, size);
    return 0;
}
#else
int main() {
    const std::array<std::uint8_t, 12> script{0x01, 10, 0x03, 20, 0x02, 5, 0x81, 0, 0x03, 7, 0x83, 0};
    run_script(script.data(), script.size());
    std::puts("book and model agree on the fixed script");
    return 0;
}
#endif
```

On Compiler Explorer (Clang 23.1): 20000 runs without a finding; with `-DPLANT_DEFECT` the fuzzer
stops with "property violated: same price at each rank" and writes the script that causes it. No
sanitizer reports this defect: every access stays inside the array, and only the comparison with
the model shows that the book is wrong. (An earlier planted defect, moving one element too many,
was found by nothing at all: it only touched a slot beyond the used range.) The script decoding here is done by hand to
keep the example free of extra headers; `FuzzedDataProvider` offers `ConsumeIntegralInRange`,
`ConsumeBool`, `ConsumeBytes` and similar for the same job.

Notes on the technique: the model must be obviously correct, not fast; compare after **every**
step, so the finding points at the first divergence; keep the value ranges small (16 prices here)
so that collisions and the full-capacity path are reached often.

## 6. AFL++, honggfuzz, FuzzTest, OSS-Fuzz

**AFL++** (from its documentation, "Fuzzing in depth"):

```bash
# not executed here
afl-clang-fast++ -std=c++20 -O1 -g -fsanitize=fuzzer -DBUILD_FUZZER parser_fuzz.cpp -o parser_afl
AFL_USE_ASAN=1 afl-clang-fast++ -std=c++20 -O1 -g -fsanitize=fuzzer -DBUILD_FUZZER parser_fuzz.cpp -o parser_afl_asan
afl-fuzz -i seeds -o findings -x fix.dict -M main -- ./parser_afl          # one main instance
afl-fuzz -i seeds -o findings -S asan1 -- ./parser_afl_asan                # secondaries: sanitizer and other variants
afl-whatsup findings/                                                       # status of all instances
afl-cmin -i findings/main/queue -o corpus_min -- ./parser_afl              # corpus minimisation
afl-tmin -i crash_input -o crash_min -- ./parser_afl                       # test-case minimisation
```

- `afl-cc` is the compiler driver; its modes are selected by the name it is called with
  (`afl-clang-fast`, `afl-clang-lto`, and others). The documentation recommends LTO mode when the
  target builds with it.
- A libFuzzer-style target is compiled with `-fsanitize=fuzzer` through the AFL++ compiler and then
  runs in persistent mode (many inputs per process). A program that reads a file or standard input
  can be fuzzed unchanged (`@@` stands for the input file), far more slowly; the persistent-mode
  macros (`__AFL_FUZZ_INIT`, `__AFL_INIT`, `__AFL_LOOP`, `__AFL_FUZZ_TESTCASE_BUF`) convert it.
- CMPLOG (`AFL_LLVM_CMPLOG=1` at build, `-c` at run) logs comparison operands to solve magic
  values and checksums.
- Its documentation advises running only one `afl-fuzz` instance per sanitizer type, with the
  remaining instances on the plain binary, because sanitizer builds are slower.

**honggfuzz** runs libFuzzer-style targets built with its compiler wrappers (`hfuzz_cc/`), in
several processes, with software or hardware coverage feedback.

**FuzzTest** turns the target into a typed property test:

```c++
// not compiled here: FuzzTest is not among Compiler Explorer's libraries. API as in its README.
void ParsesWhatItSerialises(const std::string& text) { check_one(text); }
FUZZ_TEST(WireTest, ParsesWhatItSerialises);
```

Built normally, a `FUZZ_TEST` runs briefly with random inputs as a unit test; configured with
`-DFUZZTEST_FUZZING_MODE=on` and started with `--fuzz=WireTest.ParsesWhatItSerialises` it fuzzes
with coverage guidance (its CMake quick start). Domains (`fuzztest::InRange`, `Positive`,
container and struct domains) describe structured inputs without a hand-written decoder. It is the
natural choice for a code base that already uses GoogleTest and Clang.

**OSS-Fuzz** runs the fuzz targets of accepted open-source projects continuously on Google's
infrastructure, with several engines and sanitizers, files bugs and checks fixes. A project
supplies a build script and a Dockerfile in the OSS-Fuzz repository. It is not available for
proprietary code; the same model (targets in the repository, a job that runs them for a fixed
time on every change and for hours nightly, a persisted corpus) is what to build internally.

## 7. A finding, from file to fix

1. **Reproduce**: run the target binary with the finding file as its only argument, under the
   same sanitizers. It must fail every time; if it does not, the target is not deterministic and
   that is the first bug.
2. **Minimise**: `-minimize_crash=1` or `afl-tmin`.
3. **Classify** by the first frame in your code and the report type; many finding files are one
   defect. Fix the first, re-run the others.
4. **Debug** like any crash with a reproduction: the sanitizer report usually suffices; otherwise
   `gdb --args ./parser_fuzz crash-file`, or `rr record ./parser_fuzz crash-file`
   (`gdb-and-rr.md`).
5. **Fix, then keep the input**: add the minimised file to the seed corpus and to the fixed inputs
   of the regression build, so that every test run replays it.
6. **Timeouts and out-of-memory findings** are real defects in code that handles external input:
   an attacker, or a corrupted feed, can send the same bytes. Bound the work per message.
7. Treat finding files as sensitive when the corpus came from production data.

In CI: build every target on every change; replay the whole corpus (fast, deterministic); fuzz
each target for a short fixed time with a fixed seed to catch regressions early; run long
campaigns on a schedule with the corpus stored between runs. A failing replay blocks the merge; a
new finding in a timed run is triaged, because it may be old.

## Sources

- LLVM 23.1: "libFuzzer - a library for coverage-guided fuzz testing";
  https://releases.llvm.org/23.1.0/docs/LibFuzzer.html ; `compiler-rt/lib/fuzzer/FuzzerFlags.def`.
- Clang 23.1: SanitizerCoverage.
- AFL++ 5.03c: README, `docs/fuzzing_in_depth.md`, `instrumentation/README.persistent_mode.md`;
  https://github.com/AFLplusplus/AFLplusplus
- honggfuzz: README and `docs/USAGE.md`; https://github.com/google/honggfuzz
- FuzzTest: README, `doc/quickstart-cmake.md`, `doc/domains-reference.md`, `centipede/README.md`;
  https://github.com/google/fuzztest
- google/fuzzing: "What makes a good fuzz target", "Structure-aware fuzzing", "Split inputs".
- libprotobuf-mutator README; https://github.com/google/libprotobuf-mutator
- OSS-Fuzz documentation; https://google.github.io/oss-fuzz/
- Microsoft Learn: "/fsanitize (Enable sanitizers)".
