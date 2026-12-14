# Cryptography and TLS as a consumer: libraries, rules, randomness

Checked on 2026-11-30 against the OpenSSL 4.0 manual pages and guides (with the release and
support policy pages), the BoringSSL README, the libsodium documentation and release list, the
Linux man-pages 6.19 (`getrandom(2)`, `getentropy(3)`, `random(7)`), Microsoft Learn
(`BCryptGenRandom`, `ProcessPrng`) and cppreference. The two programs below were compiled without
warnings and run on GCC 16.2 and Clang 23.1 (libstdc++ and libc++), and under ASan and UBSan on
both; the token program also on MSVC 19.51. Compiler Explorer's newest OpenSSL is 1.1.1g, so the
OpenSSL program was built against that version; every call in it was checked in the OpenSSL 4.0
documentation, and the one place where 3.0 and later have a newer form is marked. The rules are in
`.claude/rules/cpp/security.md` ("Cryptography"); this file is about using a library correctly.

## 1. Rules for a consumer

1. **No primitive, mode or protocol of your own.** That includes "simple" constructions: a hash
   of a key and a message as a MAC, a counter XORed into a key, a home-made framing of TLS
   records. Each has known failures that the reviewed constructions exist to avoid.
2. **Use the highest-level API that does the job.** TLS for a channel, an AEAD for a sealed
   message, the library's password-hashing function for passwords, its MAC or signature API for
   integrity. The lower the level, the more parameters you can get wrong.
3. **Authenticate before you trust, and before you parse.** An AEAD's `open` or a MAC check comes
   first; a parser sees only bytes that verified (`input-handling.md` section 5).
4. **Let the library compare secrets** (`CRYPTO_memcmp`, `sodium_memcmp`; `input-handling.md`
   section 6) and **wipe with the library's function** (`OPENSSL_cleanse`, `sodium_memzero`).
5. **Keys come from a CSPRNG or a key-derivation function**, never from a password directly,
   a timestamp or `<random>` (section 5).
6. **Pin the library like any dependency and follow its security releases.** A TLS stack is
   attack surface you ship: OpenSSL 4.0.3 (2026-09-29) fixed a CVE rated High, and 4.0.4, under
   development on 2026-11-30, lists a dozen more (OpenSSL `NEWS.md`).

## 2. Which library

| Library | State on 2026-11-30 | Fit |
|---|---|---|
| OpenSSL | Supported: 4.1 (released 2026-10-23, supported until 2027-11-23), 4.0 (until 2027-05-14), 3.5 LTS (until 2030-04-08). 3.0, 1.1.1 and 1.0.2 are no longer supported (the policy page says extended support is available). An LTS every two years, in April of odd years | the default TLS and general-purpose library on Linux; API and ABI stable within a major version |
| BoringSSL | Google's fork. Its README says it is not intended for general use and that there are "no guarantees of API or ABI stability" | only when you vendor it and update it together with the code that uses it, as the projects it serves do |
| libsodium | 1.0.22 (2026-04-09) | sealed messages, signatures, key exchange, password hashing, secure memory, with few parameters to choose; no TLS |

OpenSSL 4.0.0 (2026-04-14) removed SSLv3 and SSLv2 Client Hello support, engines, the deprecated
fixed-version method functions (code must use `TLS_client_method()` and set a minimum version),
custom `EVP_CIPHER` and `EVP_MD` methods, and made `ASN1_STRING` opaque; several X.509 functions
gained `const`. Code written against 3.x with deprecated calls removed is the cheapest to move.

## 3. A TLS client that verifies, and an AEAD that does not leak

<!-- only: gcc clang libcxx -->
<!-- libs: openssl:111g -->
<!-- test: gcc | -g -O1 -fsanitize=address,undefined -fno-sanitize-recover=all | expect /tampered=rejected/ | exit 0 -->
<!-- test: clang | -g -O1 -fsanitize=address,undefined -fno-sanitize-recover=all | expect /tampered=rejected/ | exit 0 -->
```cpp
// C++20
// Consuming OpenSSL: a TLS client set-up that verifies the server, and AES-256-GCM sealing
// whose open_message() never hands out plaintext that failed authentication.
#include <openssl/crypto.h>
#include <openssl/evp.h>
#include <openssl/rand.h>
#include <openssl/ssl.h>

#include <algorithm>
#include <array>
#include <cstddef>
#include <cstdio>
#include <memory>
#include <optional>
#include <span>
#include <utility>
#include <vector>

struct SslCtxFree { void operator()(SSL_CTX* p) const noexcept { SSL_CTX_free(p); } };
struct SslFree { void operator()(SSL* p) const noexcept { SSL_free(p); } };
struct CipherCtxFree { void operator()(EVP_CIPHER_CTX* p) const noexcept { EVP_CIPHER_CTX_free(p); } };
using SslCtxPtr = std::unique_ptr<SSL_CTX, SslCtxFree>;
using SslPtr = std::unique_ptr<SSL, SslFree>;
using CipherCtxPtr = std::unique_ptr<EVP_CIPHER_CTX, CipherCtxFree>;

// One context per process (or per configuration), reused for every connection.
[[nodiscard]] SslCtxPtr make_client_context() {
    SslCtxPtr ctx{SSL_CTX_new(TLS_client_method())};
    if (!ctx) { return nullptr; }
    SSL_CTX_set_verify(ctx.get(), SSL_VERIFY_PEER, nullptr);              // fail the handshake on a bad chain
    if (SSL_CTX_set_default_verify_paths(ctx.get()) != 1) { return nullptr; }   // the system trust store
    if (SSL_CTX_set_min_proto_version(ctx.get(), TLS1_2_VERSION) != 1) { return nullptr; }
    return ctx;
}

// Per connection: the name to send (SNI) and the name the certificate must carry.
[[nodiscard]] SslPtr make_connection(SSL_CTX* ctx, const char* host) {
    SslPtr ssl{SSL_new(ctx)};
    if (!ssl) { return nullptr; }
    if (SSL_set_tlsext_host_name(ssl.get(), host) != 1) { return nullptr; }
    if (SSL_set1_host(ssl.get(), host) != 1) { return nullptr; }          // without it any valid certificate passes
    return ssl;
}

constexpr std::size_t key_size = 32;
constexpr std::size_t nonce_size = 12;
constexpr std::size_t tag_size = 16;
using Key = std::array<unsigned char, key_size>;

// Output: nonce | ciphertext | tag. The nonce must never repeat under one key.
[[nodiscard]] std::optional<std::vector<unsigned char>> seal_message(const Key& key, std::span<const unsigned char> plain,
                                                             std::span<const unsigned char> associated) {
    if (!std::in_range<int>(plain.size()) || !std::in_range<int>(associated.size())) { return std::nullopt; }
    std::vector<unsigned char> out(nonce_size + plain.size() + tag_size);
    if (RAND_bytes(out.data(), static_cast<int>(nonce_size)) != 1) { return std::nullopt; }
    const CipherCtxPtr ctx{EVP_CIPHER_CTX_new()};
    int length = 0;
    if (!ctx || EVP_EncryptInit_ex(ctx.get(), EVP_aes_256_gcm(), nullptr, key.data(), out.data()) != 1 ||
        EVP_EncryptUpdate(ctx.get(), nullptr, &length, associated.data(), static_cast<int>(associated.size())) != 1 ||
        EVP_EncryptUpdate(ctx.get(), out.data() + nonce_size, &length, plain.data(), static_cast<int>(plain.size())) != 1 ||
        EVP_EncryptFinal_ex(ctx.get(), out.data() + nonce_size + plain.size(), &length) != 1 ||
        EVP_CIPHER_CTX_ctrl(ctx.get(), EVP_CTRL_AEAD_GET_TAG, static_cast<int>(tag_size),
                            out.data() + nonce_size + plain.size()) != 1) {
        return std::nullopt;
    }
    return out;
}

// The plaintext is decrypted into a private buffer and released only after the tag verified.
[[nodiscard]] std::optional<std::vector<unsigned char>> open_message(const Key& key, std::span<const unsigned char> sealed,
                                                             std::span<const unsigned char> associated) {
    if (sealed.size() < nonce_size + tag_size || !std::in_range<int>(sealed.size()) ||
        !std::in_range<int>(associated.size())) {
        return std::nullopt;
    }
    const auto nonce = sealed.first(nonce_size);
    const auto body = sealed.subspan(nonce_size, sealed.size() - nonce_size - tag_size);
    std::array<unsigned char, tag_size> tag{};
    const auto tag_bytes = sealed.last(tag_size);
    std::copy(tag_bytes.begin(), tag_bytes.end(), tag.begin());                    // the API takes a non-const pointer

    std::vector<unsigned char> plain(body.size());
    const CipherCtxPtr ctx{EVP_CIPHER_CTX_new()};
    int length = 0;
    const bool ok =
        ctx && EVP_DecryptInit_ex(ctx.get(), EVP_aes_256_gcm(), nullptr, key.data(), nonce.data()) == 1 &&
        EVP_DecryptUpdate(ctx.get(), nullptr, &length, associated.data(), static_cast<int>(associated.size())) == 1 &&
        EVP_DecryptUpdate(ctx.get(), plain.data(), &length, body.data(), static_cast<int>(body.size())) == 1 &&
        EVP_CIPHER_CTX_ctrl(ctx.get(), EVP_CTRL_AEAD_SET_TAG, static_cast<int>(tag_size), tag.data()) == 1 &&
        EVP_DecryptFinal_ex(ctx.get(), plain.data() + body.size(), &length) == 1;    // 1 only if the tag matched
    if (!ok) {
        OPENSSL_cleanse(plain.data(), plain.size());                               // unauthenticated bytes never leave
        return std::nullopt;
    }
    return plain;
}

int main() {
    const SslCtxPtr ctx = make_client_context();
    if (!ctx) { return 1; }
    const SslPtr connection = make_connection(ctx.get(), "orders.example.net");
    if (!connection || SSL_get_verify_mode(connection.get()) != SSL_VERIFY_PEER) { return 2; }
    // No network here: SSL_set_fd and SSL_connect would follow, then a check that SSL_connect returned 1.

    Key key{};
    if (RAND_bytes(key.data(), static_cast<int>(key.size())) != 1) { return 3; }
    const std::array<unsigned char, 5> message{'B', 'U', 'Y', ' ', '7'};
    const std::array<unsigned char, 4> header{0, 0, 0, 42};                         // authenticated, not encrypted

    auto sealed = seal_message(key, message, header);
    if (!sealed) { return 4; }
    const auto opened = open_message(key, *sealed, header);
    if (!opened || !std::equal(opened->begin(), opened->end(), message.begin(), message.end())) { return 5; }

    (*sealed)[nonce_size] ^= 0x01;                                                  // one flipped ciphertext bit
    if (open_message(key, *sealed, header)) { return 6; }
    (*sealed)[nonce_size] ^= 0x01;
    const std::array<unsigned char, 4> other_header{0, 0, 0, 43};
    if (open_message(key, *sealed, other_header)) { return 7; }

    OPENSSL_cleanse(key.data(), key.size());
    std::puts("verify=peer seal/open ok tampered=rejected");
    return 0;
}
```

Measured (OpenSSL 1.1.1g, GCC 16.2 and Clang 23.1): the round trip succeeds, and a flipped
ciphertext bit or a changed header makes `EVP_DecryptFinal_ex` return 0.

The TLS part, call by call (the OpenSSL 4.0 TLS client guide follows the same steps):

- **`SSL_VERIFY_PEER` and a trust store.** The default mode is `SSL_VERIFY_NONE`, under which a
  client checks the server's certificate and then continues the handshake "regardless of the
  verification result" (`SSL_CTX_set_verify(3)`); only `SSL_get_verify_result` would tell. `SSL_CTX_set_default_verify_paths` uses the system
  store; a private trust root goes in with `SSL_CTX_load_verify_locations`, never by turning
  verification off.
- **`SSL_set1_host`.** Chain verification proves the certificate was issued by a trusted
  authority, not that it was issued for this server. The OpenSSL guide says virtually all
  clients should set the expected name. `SSL_set_tlsext_host_name` only sends the name (SNI).
- **A minimum version**, TLS 1.2 in the guide, set on the context. Fixed-version methods such as
  `TLSv1_2_client_method()` were removed in 4.0.
- **`SSL_connect` must return 1.** Any other value is a failed or incomplete handshake; on
  failure `SSL_get_verify_result` tells whether verification was the cause.
- **One `SSL_CTX`, many `SSL` objects.** The guide says to reuse the context rather than create
  one per connection.
- **No "insecure" switch that can reach production.** A test that needs a private CA loads that
  CA; a flag that disables verification will be shipped one day.

The AEAD part:

- **The nonce must never repeat under one key.** With a random 96-bit nonce, libsodium's
  documentation limits AES-256-GCM to about 2^32 messages per key; XChaCha20-Poly1305, with a
  192-bit nonce, has "no practical limits". A sender that owns its key can instead use a counter
  as the nonce, which is unique by construction as long as the counter is never reset under the
  same key (persist it, or rotate the key on restart).
- **Decrypted bytes are not plaintext until the tag verified.** GCM decrypts in `Update` and
  checks the tag in `Final`; a streaming consumer that acts on `Update` output acts on forged
  data. The example decrypts into a buffer it owns and wipes it on failure.
- **Associated data** (here a header) is authenticated but not encrypted: a changed header fails
  the check exactly like a changed ciphertext.
- **Newer forms.** In OpenSSL 3.0 and later, `EVP_EncryptInit_ex` is documented as the legacy
  form of `EVP_EncryptInit_ex2`, and `EVP_aes_256_gcm()` performs an implicit fetch of the
  algorithm on each initialisation. The OpenSSL guide recommends fetching once with
  `EVP_CIPHER_fetch` and reusing the fetched object when the same operation runs many times
  (section 6). The example keeps the 1.1-compatible forms so that it compiles against the
  version available here.

## 4. Password hashing and key derivation, in one paragraph

A password is not a key. Store and check passwords with the library's password-hashing function
(libsodium `crypto_pwhash_str` and `crypto_pwhash_str_verify`, Argon2-based), whose cost
parameters are chosen so that one guess is expensive. A key that must come from other secret
material (a shared secret after key exchange) goes through the library's key-derivation function
(`EVP_KDF` in OpenSSL 3.0 and later, `crypto_kdf_derive_from_key` in libsodium), with a distinct
context per use.

## 5. Randomness

| Source | Where | Notes |
|---|---|---|
| `getrandom(buf, n, 0)` | Linux 3.17, glibc 2.25 | the kernel CSPRNG; blocks only until the pool is first initialised; reads of up to 256 bytes return in full and are not interrupted by signals once it is; larger reads may return fewer bytes. `GRND_RANDOM` is not needed: `random(7)` advises against the random source for nearly all uses |
| `getentropy(buf, n)` | glibc 2.25, OpenBSD 5.6, FreeBSD 12.0, POSIX.1-2024 | at most 256 bytes per call (`EIO` above); implemented with `getrandom` on Linux |
| `/dev/urandom` | Unix-like systems | the same source as `getrandom`; needs a file descriptor, which a sandbox may forbid |
| `BCryptGenRandom(nullptr, buf, n, BCRYPT_USE_SYSTEM_PREFERRED_RNG)`, `ProcessPrng` | Windows | `ProcessPrng` (Windows 8 and later) is documented to always return `TRUE` |
| `RAND_bytes`, `RAND_priv_bytes` | OpenSSL | a CSPRNG seeded from the operating system; returns 1 on success, which must be checked |
| `randombytes_buf` | libsodium | uses `getrandom` on recent Linux and FreeBSD; `randombytes_uniform(n)` returns an unbiased value below `n` |
| `std::random_device` | C++11 | cppreference: it "may be implemented in terms of an implementation-defined pseudo-random number engine" where no non-deterministic source exists; a known case was old MinGW-w64. Nothing in the standard calls it cryptographically secure |
| `std::mt19937` and the other `<random>` engines | C++11 | deterministic algorithms specified in full by the standard; for simulation and tests, never for tokens, keys or nonces |

Two mistakes survive a correct source:

- **Modulo bias.** `byte % 62` maps 256 values onto 62 symbols; 256 is not a multiple of 62,
  so the first eight symbols come up more often. Reject the bytes at or above the largest
  multiple, as below, or use the library's uniform function.
- **A silent fallback.** If the generator fails, there is no token. Falling back to the clock
  or to `rand()` turns a rare error into a predictable secret.

<!-- test: gcc | -g -O1 -fsanitize=address,undefined -fno-sanitize-recover=all | expect /token length 32/ | exit 0 -->
<!-- test: clang | -g -O1 -fsanitize=address,undefined -fno-sanitize-recover=all | expect /token length 32/ | exit 0 -->
```cpp
// C++20
// An unguessable token from the operating system's generator, with no modulo bias.
#include <array>
#include <cstddef>
#include <cstdio>
#include <optional>
#include <span>
#include <string>
#include <string_view>

#if defined(__linux__)
#  include <cerrno>
#  include <sys/random.h>
#elif defined(_WIN32)
#  define WIN32_LEAN_AND_MEAN
#  include <windows.h>
#  include <bcrypt.h>
#  pragma comment(lib, "bcrypt.lib")
#endif

// Fills the range from the kernel's CSPRNG. False means: no token, do not fall back to anything weaker.
[[nodiscard]] bool os_random(std::span<unsigned char> out) noexcept {
#if defined(__linux__)
    while (!out.empty()) {
        const ssize_t got = getrandom(out.data(), out.size(), 0);
        if (got < 0) {
            if (errno == EINTR) { continue; }
            return false;
        }
        out = out.subspan(static_cast<std::size_t>(got));
    }
    return true;
#elif defined(_WIN32)
    return BCRYPT_SUCCESS(BCryptGenRandom(nullptr, out.data(), static_cast<ULONG>(out.size()),
                                          BCRYPT_USE_SYSTEM_PREFERRED_RNG));
#else
    return false;
#endif
}

// byte % 62 would favour the first 256 % 62 = 8 symbols. Bytes at or above 248 (= 4 * 62) are
// rejected, so every symbol keeps exactly four byte values.
[[nodiscard]] std::optional<std::string> make_token(std::size_t length) {
    static constexpr std::string_view alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    static constexpr std::size_t limit = 256 - 256 % alphabet.size();
    static_assert(limit == 248);
    std::string token;
    token.reserve(length);
    std::array<unsigned char, 64> pool{};
    while (token.size() < length) {
        if (!os_random(pool)) { return std::nullopt; }
        for (const unsigned char byte : pool) {
            if (byte >= limit) { continue; }
            token.push_back(alphabet[byte % alphabet.size()]);
            if (token.size() == length) { break; }
        }
    }
    return token;
}

int main() {
    const auto token = make_token(32);                     // 32 symbols of log2(62) bits: about 190 bits
    if (!token || token->size() != 32) { return 1; }
    const auto again = make_token(32);
    if (!again || *again == *token) { return 2; }          // equal by chance with probability 62^-32
    std::printf("token length %zu\n", token->size());      // never log the token itself
    return 0;
}
```

A token is a secret: it gets the handling of `input-handling.md` section 7 when it must not
outlive its use, and is compared with a constant-time function.

## 6. On a hot path

- **The handshake is connection set-up, not message handling.** It allocates, verifies
  certificates and does public-key arithmetic. Connect and handshake before the session goes
  live, and keep the connection; reconnecting inside the latency budget is a design error.
- **Per message, the cost is the record's symmetric work and its framing.** Measure the
  primitive on the target CPU with `openssl speed -evp aes-256-gcm` (add `-aead` for a TLS-like
  sequence; options from `openssl-speed(1)`, not executed here), then the whole path with the
  latency harness of `.claude/skills/cpp-profiling-observability/SKILL.md`. No throughput or
  latency figure for a cipher is valid away from the machine it was measured on.
- **Fetch once, keep contexts.** With OpenSSL 3.0 and later, fetch the cipher once
  (`EVP_CIPHER_fetch`) and keep an `EVP_CIPHER_CTX` per thread; `EVP_CIPHER_CTX_reset` is the
  documented way to reuse one. The example allocates a vector and a context per call, which is
  fine for set-up code and wrong for a per-message path: preallocate the output buffers
  (`.claude/skills/cpp-memory-allocators/SKILL.md`).
- **`RAND_bytes` per message** for a nonce is avoidable: a counter nonce costs an increment.
- **Library calls block where the socket does.** On a non-blocking socket, `SSL_read_ex` and
  `SSL_write_ex` can fail with `SSL_ERROR_WANT_READ` or `SSL_ERROR_WANT_WRITE` from
  `SSL_get_error`: retry when the socket is ready, from the event loop
  (`.claude/skills/cpp-low-latency-networking/SKILL.md`).

## 7. Common mistakes

| Mistake | Consequence | Correct form |
|---|---|---|
| `SSL_CTX_set_verify(ctx, SSL_VERIFY_NONE, ...)` "for now" | any server, or anyone on the path, is accepted | `SSL_VERIFY_PEER`, a trust store, a private CA loaded explicitly where needed |
| verification on, no `SSL_set1_host` | a valid certificate for any other name is accepted | set the expected host name per connection |
| `TLSv1_2_client_method()` | does not compile on OpenSSL 4.0 | `TLS_client_method()` with `SSL_CTX_set_min_proto_version` |
| a random 96-bit nonce under one long-lived AES-GCM key | nonce reuse after enough messages breaks confidentiality and integrity | counter nonces, key rotation, or XChaCha20-Poly1305 |
| using GCM `Update` output before `Final` succeeded | acting on forged data | buffer, verify, then release |
| `memcmp` on a MAC or token | timing reveals the matching prefix | `CRYPTO_memcmp`, `sodium_memcmp` |
| `std::random_device` or `std::mt19937` for a token | predictable or implementation-defined | `getrandom`, `BCryptGenRandom`, `RAND_bytes`, `randombytes_buf` |
| `rand_bytes % n` | modulo bias | rejection sampling or `randombytes_uniform` |
| ignoring the return of `RAND_bytes` | a zero or stale buffer used as a key | check it; stop on failure |
| a vendored BoringSSL updated rarely | no stable API to update against, and missed fixes | OpenSSL or libsodium, pinned and updated with security releases |
| a key in a `std::string` | copies on growth, in moved-from objects, in logs | a fixed-size type wiped on destruction (`input-handling.md` section 7) |

## Sources

- OpenSSL: release and support policy (https://openssl-library.org/policies/releasestrat/),
  `NEWS.md` on the `openssl-4.0` branch, GitHub release list (4.1.0 of 2026-10-23); OpenSSL 4.0
  documentation: `ossl-guide-tls-client-block(7)`, `ossl-guide-libcrypto-introduction(7)`
  ("Performance"), `SSL_CTX_get_verify_mode(3)`, `EVP_aes_128_gcm(3)`, `openssl-speed(1)`;
  OpenSSL documentation (master): `EVP_EncryptInit(3)`, `RAND_bytes(3)`, `SSL_CTX_set_verify(3)`,
  `SSL_set1_host(3)`, `SSL_CTX_set_min_proto_version(3)`, `OPENSSL_cleanse(3)`,
  `CRYPTO_memcmp(3)`.
- BoringSSL README (https://boringssl.googlesource.com/boringssl/).
- libsodium documentation: "Usage", "Generating random data", "Authenticated Encryption with
  Additional Data" (limits table), "Helpers", "Secure memory"; release 1.0.22.
- Linux man-pages 6.19: `getrandom(2)`, `getentropy(3)`, `random(7)`.
- Microsoft Learn: `BCryptGenRandom`, `ProcessPrng`.
- cppreference: `std::random_device`.
