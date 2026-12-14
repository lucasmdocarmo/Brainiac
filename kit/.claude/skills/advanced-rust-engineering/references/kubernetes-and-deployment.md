# Domain 13 — Kubernetes and Deployment

Read this for containerizing Rust, cgroup interactions, operators with kube-rs, and any
"it is fast on my machine and slow in the cluster" question.

## The container build

```dockerfile
# syntax=docker/dockerfile:1
# Any tag from 1.85 (the first with edition 2024) works; pin the one the repo's rust-toolchain uses.
FROM rust:1.100 AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
# Cache mounts keep the registry and the target directory between builds.
# The target directory is a mount, so the binary is copied out of it in the same RUN.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked && \
    cp target/release/service /out-service

# glibc and libgcc present, no shell, no package manager
FROM gcr.io/distroless/cc-debian13
COPY --from=build /out-service /service
# 65532 is distroless's "nonroot" user; the pod's securityContext should also enforce non-root
USER 65532:65532
ENTRYPOINT ["/service"]
```

A Dockerfile comment must be on its own line: a `#` after an instruction is passed to
the instruction as an argument. The copy out of `target` is needed because, as the
Docker build documentation puts it, mounted files are not persisted in the final
image: only what the `RUN` instruction writes outside the mount is. The binary name `service` and the `crates` folder are
this example's. Building the image is fine locally; pushing it to a registry is the
user's step.

`--locked` makes Cargo use exactly the versions in `Cargo.lock` and fail if the lock
file is missing or would have to change; without it a dependency can change between the
build that passed CI and the one that ships.

**musl vs glibc.** `x86_64-unknown-linux-musl` links the C runtime statically by
default, so the binary runs on `scratch` and is operationally simple. The allocator is
then musl's `malloc` instead of glibc's. If you target musl with an allocation-heavy
multithreaded server, benchmark it against an explicit `#[global_allocator]` (mimalloc
or jemalloc) before accepting the default. For most services, distroless with glibc is
the simpler choice.

## The cgroup contract

Check this first for any "slow in the cluster" report.

```
limits.cpu: "2"  ──> cpu.max = 200000 100000  ──> 200 ms of CPU per 100 ms period
   (cgroup v2, the kubelet's default period)      across ALL threads in the container

worked example: 32 busy worker threads on a 64-core node, 2-CPU quota
  period starts ──> all 32 threads run ──> 200 ms of CPU used after 200/32 ≈ 6 ms
                ──> every thread throttled for the remaining ~94 ms
                ──> seen as stalls of up to ~94 ms while the node's CPU graph shows 2/64 ≈ 3%
```

Rules:

1. **Size thread pools from `std::thread::available_parallelism()`**, which on Linux
   takes the cgroup CPU quota and the affinity mask into account — not from host core
   count. tokio's default worker count comes from it (tokio's `Builder::worker_threads`
   documentation); rayon documents its default as "the number of logical CPUs" and
   points to this function, so set `num_threads` explicitly there, and in any manual
   pool. Its documentation lists the cases where it can
   over- or under-count.
2. **Check `nr_throttled` in the container's `/sys/fs/cgroup/cpu.stat`** (cgroup v2)
   before optimizing anything else. If it keeps increasing, the application profile is
   measuring the wrong thing.
3. **For latency-critical pods, consider removing the CPU limit** and relying on requests
   plus the scheduler, or use the static CPU manager policy with integer CPU requests and
   Guaranteed QoS to get exclusive cores; the Kubernetes documentation says CFS quota is
   not used for those containers.
4. **Memory limits are enforced by OOM kills, not by throttling.** What the service
   controls is its resident memory, and that includes free pages the allocator has not
   returned to the kernel. jemalloc's `background_thread` and decay options
   (`dirty_decay_ms`, `muzzy_decay_ms`), or mimalloc's purge delay
   (`MIMALLOC_PURGE_DELAY`), bring resident memory closer to live bytes. Set the
   allocator's configuration on purpose rather than discovering the default during an
   incident.

## Requests, limits, and QoS

| QoS class | Condition | Behavior |
| --- | --- | --- |
| Guaranteed | Every container has CPU and memory requests equal to its limits | Least likely to be evicted; eligible for exclusive CPUs under the static policy |
| Burstable | Not Guaranteed, and at least one container has a CPU or memory request or limit | Can use spare capacity, subject to throttling at a CPU limit |
| BestEffort | No container has any request or limit | First evicted under node pressure; unsuitable for anything with an SLO |

For a latency-sensitive Rust service: Guaranteed QoS, integer CPU request, memory request
equal to limit set from a measured RSS histogram with headroom, and hugepages requested
explicitly if the workload benefits.

## Probes and shutdown

```
readiness ──> "should traffic come to me right now"  (fails first during drain)
liveness  ──> "am I unrecoverably stuck"             (restarts the container; be conservative)
startup   ──> "am I still initializing"              (protects slow starts from liveness)
```

The drain sequence that avoids dropped requests:

```
SIGTERM ──> fail readiness immediately
        ──> keep serving until the endpoint removal has propagated (measure it: it is eventually consistent)
        ──> stop accepting new connections
        ──> await in-flight work, bounded by a drain deadline
        ──> flush traces/metrics, exit 0
terminationGracePeriodSeconds must exceed that wait + drain deadline + flush.
```

The kubelet sends SIGTERM to the container's main process and kills it when the grace
period ends. Liveness probes should not check dependencies. A probe that fails because a
database is slow restarts every replica together and turns a degradation into an
outage; the Kubernetes documentation warns that a badly chosen liveness probe can cause
cascading failures.

## Operators with kube-rs

```rust
// Cargo.toml: kube = { version = "5", features = ["runtime", "derive"] },
//             k8s-openapi = { version = "0.29", features = ["latest"] }, plus serde and schemars for the derives
// Not compiled for this page: kube is not on the Rust Playground, and the fragment needs
// the operator's own types (Ctx, Error, FeedStatus, build_statefulset). Every kube item
// was checked against the kube 5.2.0 documentation on docs.rs (and the types are still
// in the item list of 5.3.0, 2026-12-05): the `CustomResource`
// derive and its `#[kube(...)]` keys, `ResourceExt::name_any`, `Api::patch`,
// `PatchParams::apply`, `Patch::Apply` and `Action::requeue`.
#[derive(CustomResource, Deserialize, Serialize, Clone, Debug, JsonSchema)]
#[kube(group = "example.com", version = "v1", kind = "Feed", namespaced)]
// A status subresource, so that spec and status are updated separately.
#[kube(status = "FeedStatus")]
pub struct FeedSpec {
    pub symbols: Vec<String>,
    pub replicas: i32,
}

async fn reconcile(obj: Arc<Feed>, ctx: Arc<Ctx>) -> Result<Action, Error> {
    // Level-triggered: the desired state comes from the spec as it is now, never from
    // the event that caused this call. Events are hints; the object is the truth.
    let desired = build_statefulset(&obj);
    let name = obj.name_any();
    // Server-side apply: the API server records "feed-operator" as the manager of the
    // fields this patch sets.
    ctx.api
        .patch(&name, &PatchParams::apply("feed-operator"), &Patch::Apply(desired))
        .await?;
    // The periodic resync catches drift that the watch missed.
    Ok(Action::requeue(Duration::from_secs(300)))
}
```

The three properties every reconcile loop needs, because the framework will call it
repeatedly and concurrently with reality changing underneath:

1. **Idempotent** — running it twice produces the same cluster state. Server-side apply
   with a stable field manager gives this for the fields the operator applies.
2. **Level-triggered** — derive desired state from the current object, not from the delta
   that triggered the call.
3. **Bounded and requeueing** — return `Action::requeue` for the periodic resync, and
   return `Err` on a transient failure so that the `error_policy` function passed to
   `Controller::run` chooses the retry delay; never loop or sleep inside the reconcile
   function.

Rust's fit here is real: the CRD schema is generated from the same structs that
serialize the objects, so the two cannot drift apart inside one build (the CRD installed
in the cluster can still be an older one), and the part of reconcile that computes the
desired state is a pure function that unit-tests without a cluster. Applying the CRD
and deploying the operator change the cluster: those are the user's steps.

## Node tuning for latency-sensitive pods

| Lever | Effect |
| --- | --- |
| CPU Manager `static` policy + Guaranteed QoS + integer CPUs | Exclusive cores in the container's cpuset; CFS quota not used for it |
| Topology Manager `single-numa-node` | The pod is admitted only if its CPU and device allocations fit one NUMA node |
| Hugepages resource request | Fewer TLB misses; must be preallocated on the node |
| `hostNetwork: true` in the pod spec, or an SR-IOV device plugin that hands the pod a virtual function of the NIC | The pod uses the node's network namespace, or its own NIC queue; with a user-space driver such as DPDK the kernel network stack is bypassed. `hostNetwork` is rejected by the Baseline Pod Security Standard |
| Dedicated nodes: a taint on the nodes and a matching toleration on the pods | Other pods are not scheduled there, so nothing else competes for those machines |
| No swap for workloads (the default: the kubelet does not start on a node with swap on unless `failSwapOn: false`, and then defaults to `NoSwap`) | No page-in stalls |

Each of these trades density for predictability. Apply them to the pods with a latency
SLO, not to the whole cluster. They are kubelet and node settings: the cluster
operator's to change.

## Observability wiring

Expose `/metrics` in Prometheus format (`metrics-exporter-prometheus` 0.19) on a
separate port from the service port. This is a design choice, not a Kubernetes rule:
the reason is that a listener which is saturated or shedding load should not also be
the only way to see that it is. Export
traces via OTLP with tail-based sampling if the volume is high (the decision is made
after the trace's spans are seen, so it needs a component that collects them, such as
the OpenTelemetry Collector) — head-based sampling decides before the request has run
and so cannot keep the slow ones on purpose. Keep the histogram buckets aligned across
services or cross-service percentile comparisons are meaningless.
