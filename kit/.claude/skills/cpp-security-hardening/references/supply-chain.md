# Supply chain: dependencies, SBOMs, reproducible builds, signing

Checked on 2026-11-30 against the CMake 4.5.1 manual (`install(SBOM)`), the SPDX 3.0.1 and
CycloneDX specification pages, the OSV-Scanner documentation, the Syft README and release list,
the Sigstore documentation (cosign), SLSA v1.2, reproducible-builds.org and the GCC 16.2 manual.
No command in this file was executed here; each option was checked in the tool's own
documentation. Running any of them (they download, upload or sign) is the user's decision
(`.claude/brainiac/BRAINIAC.md`). How to pin dependencies in CMake, vcpkg and Conan is in
`.claude/skills/cpp-build-tooling/references/dependencies.md`; this file is about what an
attacker can do with the chain and what evidence a release should carry.

## 1. What the chain is, for a C++ product

| Link | What can go wrong | Control |
|---|---|---|
| Source dependencies (vendored copies, submodules, `FetchContent`, vcpkg ports, Conan recipes) | a changed archive or tag, a typo-squatted package, a known vulnerability in the version you use | pin by content (commit hash, `URL_HASH`, lock file), scan against an advisory database (section 2) |
| Their build scripts | a dependency's CMake files, portfile or recipe run with your build's privileges | review additions and lock-file changes; build in an isolated CI environment without release secrets |
| The toolchain and sysroot | a different compiler, standard library or linker changes the binary and its hardening | pin the toolchain (an image digest or a package version) and record it in the build output |
| The build itself | non-determinism hides a substituted input; flags differ from what the build files say | reproducible builds (section 4), and verification of the artefact (`compiler-linker-hardening.md` section 8) |
| Distribution | a substituted binary or package | signatures and provenance (section 5) |

`.claude/rules/cpp/security.md` already requires that dependencies come from the manifest, stay
pinned, and are added only after checking maintenance, licence and known vulnerabilities.

## 2. Known vulnerabilities in what you use

C and C++ have no single package registry, so a scanner can only match what it can identify.

- **OSV-Scanner** (Google; frontend to the OSV.dev database) reads `conan.lock` for C/C++. For
  submodules it uses the commit each submodule is checked out at; for vendored copies without git
  history it asks OSV's `determineversion` API to estimate the version from the files. That
  request sends file hashes to OSV.dev; the documentation describes an offline mode. Command form
  from its documentation: `osv-scanner scan source -r <directory>`.
- **SBOM-based scanning**: generate an SBOM (section 3), then match it with a scanner that reads
  the format. Anchore's Syft (v1.57.2, 2026-11-16) produces SPDX or CycloneDX from container
  images and file systems (`syft <source> -o spdx-json=sbom.spdx.json -o cyclonedx-json=sbom.cdx.json`)
  and pairs with Grype for matching. It reports what its catalogers recognise; check its
  supported ecosystems against the package manager you use before trusting a clean result.
- **The advisories of each dependency** (OpenSSL's `NEWS.md` and security advisories, a
  project's GitHub security tab) are the primary source when a scanner is unsure.

A finding is triaged like a bug: is the vulnerable function reachable from this product, with
input an attacker controls? Record the answer next to the dependency so the next scan does not
repeat the work.

## 3. Software bills of materials

| Format | State on 2026-11-30 | Notes |
|---|---|---|
| SPDX | specification 3.0.1 ("System Package Data Exchange"); SPDX is published as ISO/IEC 5962:2021 | JSON-LD serialisation in 3.0 |
| CycloneDX | 1.7 (2025-10-21); standardised as ECMA-424 | JSON, XML, Protocol Buffers |

**CMake 4.5 can write one.** `install(SBOM <name> EXPORTS <export-names>...)` (added in 4.5)
generates an SBOM for the targets of the listed export sets and installs it with the project; the
only format is SPDX 3.0.1 in JSON-LD (`FORMAT spdx` or `spdx-3.0.1+json`). Licences come from each
target's `SPDX_LICENSE` property or from `DEFAULT_LICENSE`. The manual notes one limit: no SBOM
for targets with generator expressions in `LINK_LIBRARIES` or `INTERFACE_LINK_LIBRARIES` unless
they are guarded by `LINK_ONLY`. Not executed here:

```cmake
# CMake 4.5 or later; option names from the install() manual page.
install(TARGETS order_gateway EXPORT gateway_targets RUNTIME DESTINATION bin)
install(SBOM order_gateway
        EXPORTS gateway_targets
        VERSION 2.4.1
        DEFAULT_LICENSE "LicenseRef-Proprietary"
        FORMAT spdx-3.0.1+json)
```

What an SBOM is worth depends on what it records. Vendored code that no package manager knows
about, header-only libraries copied into the tree and statically linked libraries appear only if
the build or the author puts them there. Treat the SBOM as a build output that is reviewed, not
as proof of completeness.

## 4. Reproducible builds

A build is reproducible when the same source, toolchain and instructions give bit-identical
output. It lets a second party rebuild and compare, which is what makes a substituted input or a
compromised build machine visible. The usual sources of difference in C++ builds, and the fix:

| Source of difference | Fix |
|---|---|
| `__DATE__`, `__TIME__`, `__TIMESTAMP__` | remove them; GCC's `-Wdate-time` warns on each use. GCC replaces `__DATE__` and `__TIME__` with the value of `SOURCE_DATE_EPOCH` when that variable is set |
| absolute build paths in `__FILE__`, assertion messages and debug information | `-ffile-prefix-map=OLD=NEW` (GCC 8, Clang 10; it combines `-fdebug-prefix-map` and `-fmacro-prefix-map`) |
| a toolchain that floats | the compiler, standard library and linker pinned by version or image digest |
| unpinned dependencies | section 1, and the lock files committed |
| file order, archive timestamps, parallel build races | build tooling settings; compare two builds to find them |

Tools from reproducible-builds.org: `diffoscope` shows where two files or directories differ, down
to sections and disassembly; `reprotest` builds the same source in varied environments and checks
that the results match.

None of this costs anything at run time. `-ffile-prefix-map` also keeps the build machine's
directory layout out of the shipped binary (`reverse-engineering-awareness.md`).

GCC's `-frecord-gcc-switches` records the compiler command line in the object file, which lets a
release check confirm the hardening flags were really used; the same record discloses the
command line to anyone holding the binary, so decide which artefact carries it.

## 5. Signing and provenance, in outline

- **Sign what you publish, and verify before you install.** Sigstore's `cosign` signs a file and
  writes a bundle (`cosign sign-blob <file> --bundle <file>.sigstore.json`); verification checks
  the signature and the signer's identity and its issuer
  (`cosign verify-blob <file> --bundle <file>.sigstore.json --certificate-identity=<identity>
  --certificate-oidc-issuer=<issuer>`). Code signing on Windows and package signatures on Linux
  distributions follow the platform's own tools.
- **Provenance** records how an artefact was built: which source revision, which build platform,
  which instructions. SLSA v1.2 (the current version) defines a Build Track with three levels:
  L1 "Provenance exists", L2 "Hosted build platform" (the platform generates and signs the
  provenance), L3 "Hardened builds" (forging it requires exploiting the build platform). v1.2
  adds a Source Track.
- **Signing keys and release credentials are secrets** (`.claude/rules/cpp/security.md`): never in
  the repository, never available to jobs that build untrusted changes.

## 6. On a latency-critical product

Supply-chain controls run at build and release time and cost nothing on the hot path. Two points
touch it:

- **A dependency update changes the hot path's code.** Treat a lock-file change like a source
  change: rerun the benchmark gate (`.claude/skills/cpp-profiling-observability/SKILL.md`) and
  the binary checks, and read the dependency's change log for allocation, locking or system-call
  changes.
- **A toolchain update changes code generation and hardening defaults** (whether the compiler
  produces a PIE, which `-fhardened` options a release enables). Pin it, and upgrade it as a task
  of its own with before and after measurements (`.claude/skills/cpp-compilers-codegen/SKILL.md`).

## 7. Checklist for a release

- Every dependency is pinned by content and listed in the repository; the lock files changed
  only in reviewed commits.
- A vulnerability scan of the pinned set ran, and each finding has a recorded decision.
- An SBOM was generated for the shipped artefacts and reviewed for missing components.
- Two builds from the same inputs produce identical binaries, or the remaining differences are
  known and listed.
- The binary checks of `compiler-linker-hardening.md` section 8 pass on the artefact that ships.
- The artefact is signed; its provenance names the source revision and build platform.

## Sources

- CMake 4.5.1: `install()` (the `SBOM` form):
  https://cmake.org/cmake/help/v4.5/command/install.html
- SPDX: specification page (https://spdx.dev/use/specifications/), SPDX 3.0.1
  (https://spdx.github.io/spdx-spec/v3.0.1/).
- CycloneDX: specification overview (https://cyclonedx.org/specification/overview/).
- OSV-Scanner: overview and "Supported languages and lockfiles"
  (https://google.github.io/osv-scanner/).
- Syft: README and release v1.57.2 (https://github.com/anchore/syft).
- Sigstore: "Signing Blobs", "Verifying Signatures" (https://docs.sigstore.dev/).
- SLSA v1.2: "About SLSA", "Build Track: Basics" (https://slsa.dev/spec/v1.2/).
- reproducible-builds.org: `SOURCE_DATE_EPOCH`, "Build path", "Tools".
- GCC 16.2 manual: `-Wdate-time`, `-frecord-gcc-switches`, "Environment Variables"
  (`SOURCE_DATE_EPOCH`).
