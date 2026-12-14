---
name: cpp-coding-standards
description: C++ coding standards built on the C++ Core Guidelines, with the exact rule numbers and titles. Use when writing, reviewing or refactoring C++ to choose between language features (enum vs enum class, raw vs smart pointer, exception vs error code), to check a class, function or interface against the guidelines, or to cite the rule behind a review comment.
---

# C++ coding standards (C++ Core Guidelines)

Coding standards for C++ taken from the [C++ Core Guidelines](https://isocpp.github.io/CppCoreGuidelines/CppCoreGuidelines)
(editors Bjarne Stroustrup and Herb Sutter). Every rule number and title below was checked against the
guidelines' source on 2026-11-25 and again on 2026-11-30 (document dated Jun 14, 2026, still the
current version). Titles are quoted as written; a standard tag such as (C++20) or a gloss such as
(the "rule of zero") after a title is this kit's, as is the text around them.

**The repo decides first.** Its `AGENTS.md`, its `.clang-tidy`, its naming and its error strategy win over
a guideline (`.claude/rules/00-brainiac.md`). The guidelines themselves say so for naming and layout: the
NL rules are "suggestions", and consistency beats personal taste.

**Mind the standard.** A rule that needs a newer standard is tagged, for example (C++20). Check what the
repo builds with before applying it (`.claude/skills/cpp-standards/SKILL.md`).

## When to use

- Writing new C++ (classes, functions, templates, interfaces).
- Reviewing or refactoring C++, and citing the rule behind a comment.
- Choosing between language features.

Adapt, don't force: in code that cannot use exceptions, dynamic allocation or the full standard library
(embedded, kernel, hard real time), the E.25 to E.27 rules and the repo's constraints replace the defaults.

## Six principles behind the rules

1. **Resources are owned by objects** (P.8, R.1, E.6, CP.20): bind a resource's lifetime to an object's.
2. **Immutable by default** (P.10, Con.1 to Con.5, ES.25): start `const` or `constexpr`; mutation is the exception.
3. **Type safety** (P.4, I.4, ES.46 to ES.49, Enum.3): let the type system reject mistakes at compile time.
4. **Express intent** (P.3, F.1, NL.1, NL.2, T.10): names, types and concepts say what the code is for.
5. **Keep it simple** (F.2, F.3, ES.5, Per.4, Per.5): simple code is easier to get right, and not slower by default.
6. **Values over pointers** (C.10, R.3, R.5, F.20, CP.31): return by value, prefer scoped objects.

## Philosophy and interfaces (P, I)

| Rule | Title |
|------|-------|
| **P.1** | Express ideas directly in code |
| **P.3** | Express intent |
| **P.4** | Ideally, a program should be statically type safe |
| **P.5** | Prefer compile-time checking to run-time checking |
| **P.8** | Don't leak any resources |
| **P.10** | Prefer immutable data to mutable data |
| **I.1** | Make interfaces explicit |
| **I.2** | Avoid non-`const` global variables |
| **I.4** | Make interfaces precisely and strongly typed |
| **I.11** | Never transfer ownership by a raw pointer (`T*`) or reference (`T&`) |
| **I.23** | Keep the number of function arguments low |

```cpp
// DO (I.4): the type carries the unit, the signature shows what is read and what is returned
struct Kelvin {
    double value;
};

Kelvin heat(Kelvin start, double joules);

// DON'T
double heat(double* temp, double x);   // which unit? is temp an input, an output, an array? who owns it?
int g_counter = 0;                     // I.2: non-const global
```

## Functions (F)

| Rule | Title |
|------|-------|
| **F.1** | "Package" meaningful operations as carefully named functions |
| **F.2** | A function should perform a single logical operation |
| **F.3** | Keep functions short and simple |
| **F.4** | If a function might have to be evaluated at compile time, declare it `constexpr` |
| **F.6** | If your function must not throw, declare it `noexcept` |
| **F.8** | Prefer pure functions |
| **F.16** | For "in" parameters, pass cheaply-copied types by value and others by reference to `const` |
| **F.20** | For "out" output values, prefer return values to output parameters |
| **F.21** | To return multiple "out" values, prefer returning a struct |
| **F.43** | Never (directly or indirectly) return a pointer or a reference to a local object |
| **F.45** | Don't return a `T&&` |
| **F.48** | Don't `return std::move(local)` |
| **F.49** | Don't return `const T` |
| **F.53** | Avoid capturing by reference in lambdas that will be used non-locally, including returned, stored on the heap, or passed to another thread |
| **F.55** | Don't use `va_arg` arguments |

```cpp
#include <string>
#include <string_view>   // C++17

void print(int x);                        // F.16: cheap to copy, by value
void analyze(const std::string& data);    // F.16: not cheap, by reference to const
void store(std::string s);                // a sink takes by value and moves from it

// F.20, F.21: return the results
struct ParseResult {
    std::string token;
    int position;
};

ParseResult parse(std::string_view input);

// DON'T: output parameters hide what the function produces
void parse(std::string_view input, std::string& token, int& pos);
```

`noexcept` is a promise, not an optimisation hint: a `noexcept` function that throws ends the program
with `std::terminate` (F.6). Mark move operations, `swap` and destructors; mark the rest only when
failure is truly impossible or the program cannot survive it.

## Classes and hierarchies (C)

| Rule | Title |
|------|-------|
| **C.2** | Use `class` if the class has an invariant; use `struct` if the data members can vary independently |
| **C.9** | Minimize exposure of members |
| **C.12** | Don't make data members `const` or references in a copyable or movable type |
| **C.20** | If you can avoid defining default operations, do (the "rule of zero") |
| **C.21** | If you define or `=delete` any copy, move, or destructor function, define or `=delete` them all |
| **C.35** | A base class destructor should be either public and virtual, or protected and non-virtual |
| **C.41** | A constructor should create a fully initialized object |
| **C.46** | By default, declare single-argument constructors explicit |
| **C.66** | Make move operations `noexcept` |
| **C.67** | A polymorphic class should suppress public copy/move |
| **C.82** | Don't call virtual functions in constructors and destructors |
| **C.90** | Rely on constructors and assignment operators, not `memset` and `memcpy` |
| **C.121** | If a base class is used as an interface, make it a pure abstract class |
| **C.128** | Virtual functions should specify exactly one of `virtual`, `override`, or `final` |
| **C.140** | Do not provide different default arguments for a virtual function and an overrider |

### Rule of zero (C.20)

```cpp
#include <string>

struct Employee {
    std::string name;
    std::string department;
    int id{};
    // no destructor, no copy or move operations: the members already do the right thing
};
```

### All five, when a class manages a resource itself (C.21)

Prefer a member that already owns the resource (`std::vector`, `std::unique_ptr`), which brings you back
to the rule of zero. When you do write them, write all five, make the moves `noexcept`, and make copy
assignment safe if the allocation throws.

```cpp
#include <algorithm>
#include <cstddef>
#include <memory>
#include <utility>

class Buffer {
public:
    explicit Buffer(std::size_t size)
        : size_(size), data_(std::make_unique<char[]>(size)) {}

    ~Buffer() = default;

    Buffer(const Buffer& other)
        : size_(other.size_), data_(std::make_unique<char[]>(other.size_)) {
        std::copy_n(other.data_.get(), size_, data_.get());
    }

    Buffer& operator=(const Buffer& other) {
        if (this != &other) {
            Buffer copy(other);        // may throw: *this is untouched if it does
            swap(copy);
        }
        return *this;
    }

    Buffer(Buffer&& other) noexcept
        : size_(std::exchange(other.size_, 0)), data_(std::move(other.data_)) {}

    Buffer& operator=(Buffer&& other) noexcept {
        Buffer moved(std::move(other));
        swap(moved);
        return *this;
    }

    void swap(Buffer& other) noexcept {
        std::swap(size_, other.size_);
        std::swap(data_, other.data_);
    }

    std::size_t size() const noexcept { return size_; }

private:
    std::size_t size_;                 // declared first: members are initialized in declaration order
    std::unique_ptr<char[]> data_;
};
```

### Hierarchies (C.35, C.67, C.121, C.128)

```cpp
#include <numbers>   // C++20

class Shape {
public:
    virtual ~Shape() = default;                 // C.35
    virtual double area() const = 0;            // C.121: an interface is a pure abstract class

    Shape(const Shape&) = delete;               // C.67: copying through a base would slice
    Shape& operator=(const Shape&) = delete;

protected:
    Shape() = default;
};

class Circle final : public Shape {
public:
    explicit Circle(double radius) : radius_(radius) {}                             // C.46
    double area() const override { return std::numbers::pi * radius_ * radius_; }   // C.128

private:
    double radius_;
};
```

### `const` data members: C.12, not Con.4

Con.4 is about objects (a local `const int`), not data members. A `const` or reference data member
makes a type copy-constructible but not assignable, which surprises every container and algorithm that
assigns. Keep the member non-`const`, private, and give no setter; the class is then immutable from
outside and still assignable. A `const` member is fine only in a type that is neither copyable nor
movable.

## Resource management (R)

| Rule | Title |
|------|-------|
| **R.1** | Manage resources automatically using resource handles and RAII (Resource Acquisition Is Initialization) |
| **R.3** | A raw pointer (a `T*`) is non-owning |
| **R.5** | Prefer scoped objects, don't heap-allocate unnecessarily |
| **R.10** | Avoid `malloc()` and `free()` |
| **R.11** | Avoid calling `new` and `delete` explicitly |
| **R.13** | Perform at most one explicit resource allocation in a single expression statement |
| **R.20** | Use `unique_ptr` or `shared_ptr` to represent ownership |
| **R.21** | Prefer `unique_ptr` over `shared_ptr` unless you need to share ownership |
| **R.22** | Use `make_shared()` to make `shared_ptr`s |
| **R.23** | Use `make_unique()` to make `unique_ptr`s (C++14) |

```cpp
#include <memory>
#include <stdexcept>
#include <string>

// A C library that hands out a handle the caller must release.
extern "C" {
struct db_handle;
db_handle* db_open(const char* path);
void db_close(db_handle* handle);
}

// R.1: a unique_ptr with a deleter is a complete RAII type, and the class that holds one
// needs no special members of its own (rule of zero).
struct DbCloser {
    void operator()(db_handle* handle) const noexcept { db_close(handle); }
};
using DbPtr = std::unique_ptr<db_handle, DbCloser>;

DbPtr open_database(const std::string& path) {
    DbPtr db{db_open(path.c_str())};
    if (!db) throw std::runtime_error("cannot open " + path);
    return db;
}

// R.3: a raw pointer or reference observes; it never owns
struct Widget { void draw() const {} };

void render(const Widget* w) {
    if (w != nullptr) w->draw();
}
```

## Expressions and statements (ES)

| Rule | Title |
|------|-------|
| **ES.5** | Keep scopes small |
| **ES.12** | Do not reuse names in nested scopes |
| **ES.20** | Always initialize an object |
| **ES.23** | Prefer the `{}`-initializer syntax |
| **ES.25** | Declare an object `const` or `constexpr` unless you want to modify its value later on |
| **ES.28** | Use lambdas for complex initialization, especially of `const` variables |
| **ES.45** | Avoid "magic constants"; use symbolic constants |
| **ES.46** | Avoid lossy (narrowing, truncating) arithmetic conversions |
| **ES.47** | Use `nullptr` rather than `0` or `NULL` |
| **ES.48** | Avoid casts |
| **ES.49** | If you must use a cast, use a named cast |
| **ES.50** | Don't cast away `const` |
| **ES.100** | Don't mix signed and unsigned arithmetic |

```cpp
#include <chrono>
#include <string>
#include <vector>

struct Config {
    std::chrono::seconds timeout{};
    int retries{};
};

Config load(bool fast) {
    const int max_retries{3};                       // ES.20, ES.23, ES.25
    const std::vector<int> primes{2, 3, 5, 7};      // braces call the initializer_list constructor:
                                                    // std::vector<int>{10, 2} has two elements, (10, 2) has ten
    const Config config = [&] {                     // ES.28
        Config c;
        c.timeout = fast ? std::chrono::seconds{5} : std::chrono::seconds{30};
        c.retries = max_retries;
        return c;
    }();
    return config;
}
```

## Error handling (E)

| Rule | Title |
|------|-------|
| **E.1** | Develop an error-handling strategy early in a design |
| **E.2** | Throw an exception to signal that a function can't perform its assigned task |
| **E.3** | Use exceptions for error handling only |
| **E.6** | Use RAII to prevent leaks |
| **E.12** | Use `noexcept` when exiting a function because of a `throw` is impossible or unacceptable |
| **E.14** | Use purpose-designed user-defined types as exceptions (not built-in types) |
| **E.15** | Throw by value, catch exceptions from a hierarchy by reference |
| **E.16** | Destructors, deallocation, `swap`, and exception type copy/move construction must never fail |
| **E.17** | Don't try to catch every exception in every function |
| **E.25** | If you can't throw exceptions, simulate RAII for resource management |
| **E.26** | If you can't throw exceptions, consider failing fast |
| **E.27** | If you can't throw exceptions, use error codes systematically |
| **E.28** | Avoid error handling based on global state (e.g. `errno`) |

```cpp
#include <stdexcept>
#include <string>

class AppError : public std::runtime_error {             // E.14
public:
    using std::runtime_error::runtime_error;
};

class NetworkError : public AppError {
public:
    NetworkError(const std::string& message, int status)
        : AppError(message), status_(status) {}
    int status() const noexcept { return status_; }

private:
    int status_;
};

int fetch(bool reachable) {
    if (!reachable) throw NetworkError("connection refused", 503);   // E.2, E.15: throw by value
    return 200;
}

int run() {
    try {
        return fetch(false);
    } catch (const NetworkError& e) {                    // E.15: catch by reference, most derived first
        return e.status();
    }
    // E.17: nothing else is caught here; an error this function cannot handle goes to a caller that can
}
```

A code base built without exceptions follows E.25 to E.27 instead: check that an object is valid after
construction, return errors from every function that can fail and check every one (`[[nodiscard]]`,
C++17; `std::expected`, C++23), and stop the program on an error it cannot recover from.

## Constants and immutability (Con)

| Rule | Title |
|------|-------|
| **Con.1** | By default, make objects immutable |
| **Con.2** | By default, make member functions `const` |
| **Con.3** | By default, pass pointers and references to `const`s |
| **Con.4** | Use `const` to define objects with values that do not change after construction |
| **Con.5** | Use `constexpr` for values that can be computed at compile time |

```cpp
#include <string>
#include <utility>

class Sensor {
public:
    explicit Sensor(std::string id) : id_(std::move(id)) {}

    const std::string& id() const noexcept { return id_; }      // Con.2
    double last_reading() const noexcept { return reading_; }
    void record(double value) noexcept { reading_ = value; }    // non-const only where it mutates

private:
    std::string id_;        // not const (C.12): private with no setter keeps it fixed and the type assignable
    double reading_{0.0};
};

inline constexpr int max_sensors = 256;   // Con.5; lower case, because ALL_CAPS is for macros (NL.9).
                                          // `inline` (C++17) gives a header constant one definition program-wide
```

## Concurrency (CP)

| Rule | Title |
|------|-------|
| **CP.2** | Avoid data races |
| **CP.3** | Minimize explicit sharing of writable data |
| **CP.4** | Think in terms of tasks, rather than threads |
| **CP.8** | Don't try to use `volatile` for synchronization |
| **CP.20** | Use RAII, never plain `lock()`/`unlock()` |
| **CP.21** | Use `std::lock()` or `std::scoped_lock` to acquire multiple `mutex`es |
| **CP.22** | Never call unknown code while holding a lock (e.g., a callback) |
| **CP.26** | Don't `detach()` a thread |
| **CP.31** | Pass small amounts of data between threads by value, rather than by reference or pointer |
| **CP.42** | Don't `wait` without a condition |
| **CP.44** | Remember to name your `lock_guard`s and `unique_lock`s |
| **CP.50** | Define a `mutex` together with the data it guards. Use `synchronized_value<T>` where possible |
| **CP.100** | Don't use lock-free programming unless you absolutely have to |

```cpp
#include <condition_variable>
#include <mutex>
#include <queue>

class WorkQueue {
public:
    void push(int value) {
        {
            std::lock_guard<std::mutex> lock(mutex_);    // CP.20, CP.44: RAII, and named
            queue_.push(value);
        }
        ready_.notify_one();                             // notify after releasing the lock
    }

    int pop() {
        std::unique_lock<std::mutex> lock(mutex_);
        ready_.wait(lock, [this] { return !queue_.empty(); });   // CP.42: always with a predicate
        const int value = queue_.front();
        queue_.pop();
        return value;
    }

private:
    std::mutex mutex_;                  // CP.50: the mutex sits with the data it guards
    std::condition_variable ready_;
    std::queue<int> queue_;
};

struct Account {
    std::mutex mutex;
    double balance{};
};

void transfer(Account& from, Account& to, double amount) {
    std::scoped_lock lock(from.mutex, to.mutex);         // CP.21 (C++17): both, without deadlock
    from.balance -= amount;
    to.balance += amount;
}
```

`std::lock_guard<std::mutex>(m);` without a name creates a temporary that unlocks at the end of the
same statement: the code after it runs unprotected (CP.44).

## Templates and generic programming (T)

| Rule | Title |
|------|-------|
| **T.1** | Use templates to raise the level of abstraction of code |
| **T.2** | Use templates to express algorithms that apply to many argument types |
| **T.10** | Specify concepts for all template arguments (C++20) |
| **T.11** | Whenever possible use standard concepts (C++20) |
| **T.13** | Prefer the shorthand notation for simple, single-type argument concepts (C++20) |
| **T.43** | Prefer `using` over `typedef` for defining aliases |
| **T.47** | Avoid highly visible unconstrained templates with common names |
| **T.120** | Use template metaprogramming only when you really need to |
| **T.144** | Don't specialize function templates |

```cpp
#include <algorithm>
#include <concepts>    // C++20
#include <ranges>      // C++20
#include <string>
#include <utility>

template <std::integral T>                      // T.10, T.11
constexpr T greatest_common_divisor(T a, T b) {
    while (b != 0) a = std::exchange(b, a % b);
    return a;
}

void sort_in_place(std::ranges::random_access_range auto& range) {    // T.13
    std::ranges::sort(range);
}

template <typename T>
concept Serializable = requires(const T& value) {
    { value.serialize() } -> std::convertible_to<std::string>;
};
```

Before C++20, state the requirement in a comment and enforce what you can with `static_assert` and type
traits. To vary a function template's behaviour for one type, overload it; don't specialize it (T.144).

## Standard library (SL)

| Rule | Title |
|------|-------|
| **SL.1** | Use libraries wherever possible |
| **SL.2** | Prefer the standard library to other libraries |
| **SL.con.1** | Prefer using STL `array` or `vector` instead of a C array |
| **SL.con.2** | Prefer using STL `vector` by default unless you have a reason to use a different container |
| **SL.str.1** | Use `std::string` to own character sequences |
| **SL.str.2** | Use `std::string_view` or `gsl::span<char>` to refer to character sequences (C++17) |
| **SL.io.50** | Avoid `endl` |

`std::endl` writes a newline and flushes the stream; write `'\n'` and flush only where you mean to.
A `std::string_view` does not own: never return one that points into a local string, and never store one
past the lifetime of what it views.

## Enumerations (Enum)

| Rule | Title |
|------|-------|
| **Enum.1** | Prefer enumerations over macros |
| **Enum.3** | Prefer class enums over "plain" enums |
| **Enum.5** | Don't use `ALL_CAPS` for enumerators |
| **Enum.6** | Avoid unnamed enumerations |

```cpp
enum class Color { red, green, blue };     // Enum.3, Enum.5

// DON'T
enum { RED, GREEN, BLUE };                 // unnamed, unscoped, ALL_CAPS
#define MAX_SIZE 100                       // Enum.1, ES.45: use constexpr
```

## Source files and naming (SF, NL)

| Rule | Title |
|------|-------|
| **SF.1** | Use a `.cpp` suffix for code files and `.h` for interface files if your project doesn't already follow another convention |
| **SF.7** | Don't write `using namespace` at global scope in a header file |
| **SF.8** | Use `#include` guards for all header files |
| **SF.10** | Avoid dependencies on implicitly `#include`d names |
| **SF.11** | Header files should be self-contained |
| **NL.1** | Don't say in comments what can be clearly stated in code |
| **NL.2** | State intent in comments |
| **NL.5** | Avoid encoding type information in names |
| **NL.8** | Use a consistent naming style |
| **NL.9** | Use `ALL_CAPS` for macro names only |
| **NL.10** | Prefer `underscore_style` names |

- **Include guards (SF.8).** The guidelines ask for `#include` guards and advise against `#pragma once`
  because it is a vendor extension, not standard C++. Many code bases use `#pragma once` anyway; follow
  the repo. With guards, put the library or component in the macro name, not the file name alone.
- **Naming (NL.8, NL.10).** NL.10 describes itself as a default for when you have a choice. A repo with
  an established style keeps it; what matters is that the style is consistent.

```cpp
#ifndef PROJECT_NET_CONNECTION_H     // SF.8
#define PROJECT_NET_CONNECTION_H

#include <string>                    // SF.11: includes what it uses
#include <string_view>

namespace project::net {             // nested namespace definition: C++17

class connection {
public:
    explicit connection(std::string host);
    void send(std::string_view message);
    bool is_open() const noexcept;

private:
    std::string host_;
};

}  // namespace project::net

#endif  // PROJECT_NET_CONNECTION_H
```

## Performance (Per)

| Rule | Title |
|------|-------|
| **Per.1** | Don't optimize without reason |
| **Per.2** | Don't optimize prematurely |
| **Per.4** | Don't assume that complicated code is necessarily faster than simple code |
| **Per.5** | Don't assume that low-level code is necessarily faster than high-level code |
| **Per.6** | Don't make claims about performance without measurements |
| **Per.7** | Design to enable optimization |
| **Per.10** | Rely on the static type system |
| **Per.11** | Move computation from run time to compile time |
| **Per.19** | Access memory predictably |

```cpp
#include <array>
#include <cstddef>

// Per.11: computed by the compiler (constexpr lambdas need C++17)
constexpr auto squares = [] {
    std::array<int, 16> table{};
    for (std::size_t i = 0; i < table.size(); ++i) table[i] = static_cast<int>(i * i);
    return table;
}();

static_assert(squares[5] == 25);
```

Per.19 in practice: a `std::vector<Point>` keeps its elements side by side; a
`std::vector<std::unique_ptr<Point>>` scatters them and follows a pointer for each. Choose the second
only when the elements need stable addresses or are polymorphic, and measure before claiming a gain (Per.6).

On a latency-critical path the Per rules are the start, not the whole list. The kit's
`.claude/rules/cpp/hot-path.md` adds: no allocation, system call or blocking lock in the steady state;
data laid out for the cache, with writers on separate cache lines; static dispatch where the targets
are known at compile time; and latency reported as p50 to p99.99 plus the maximum, not as a mean.
Per.6 applies to each of them: show the counters (`perf stat`) and the tail before and after.

## Checklist before calling C++ work done

- [ ] No explicit `new`/`delete` or `malloc`/`free`; ownership is a value, a container or a smart pointer (R.10, R.11, R.20)
- [ ] Every object is initialized where it is declared (ES.20)
- [ ] `const` or `constexpr` unless it is modified later; member functions `const` where they can be (ES.25, Con.2)
- [ ] `enum class`, `nullptr`, no narrowing conversion, no C-style cast (Enum.3, ES.47, ES.46, ES.48, ES.49)
- [ ] Single-argument constructors are `explicit` (C.46)
- [ ] Rule of zero, or all five special members with `noexcept` moves (C.20, C.21)
- [ ] No `const` or reference data member in a copyable or movable type (C.12)
- [ ] Base class destructor is public and virtual, or protected and non-virtual; overriders say `override` (C.35, C.128)
- [ ] Nothing returns a pointer, reference or view to a local (F.43)
- [ ] Templates are constrained where the standard allows it (T.10, C++20)
- [ ] No `using namespace` at global scope in a header; headers are guarded and self-contained (SF.7, SF.8, SF.11)
- [ ] Locks are RAII objects with names; waits have a predicate; no detached thread (CP.20, CP.44, CP.42, CP.26)
- [ ] Errors follow the repo's one strategy; exceptions are user-defined types, thrown by value and caught by reference (E.1, E.14, E.15)
- [ ] No performance claim without a measurement (Per.6)
