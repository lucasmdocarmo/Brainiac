# Kubernetes, Slurm, KEDA and Terraform for latency-sensitive Rust services

What a cluster manager decides for a latency-critical process (which CPUs, which memory
node, which devices, which limits), what it leaves to the host, and what the process should
check at start-up. Checked on 2026-11-30 against kubernetes.io (the releases page; "Control
CPU Management Policies on the Node", "Resource Managers", "Control Topology Management
Policies on a node", "Utilizing the NUMA-aware Memory Manager", "Pod Quality of Service
Classes", "Manage HugePages"; Kubernetes 1.37, latest patch 1.37.3 of 2026-11-25 when
re-checked on 2026-12-07, with 1.38 then at release candidate 0), the
`srun` manual page of Slurm 26.11, the KEDA 2.21 documentation (ScaledObject specification,
"Scaling Deployments"), the Terraform repository's `LICENSE`, and GitHub release data.

Cluster, node and kubelet configuration, manifests and job submissions act on shared
systems; the cluster's administrators apply them. Nothing here was applied ("not executed
here"). The baseline for probes, shutdown, QoS classes and the cgroup quota arithmetic is
`.claude/skills/advanced-rust-engineering/references/kubernetes-and-deployment.md`; this
file goes deeper on placement.

## 1. Who decides what

| Decision | Kubernetes 1.37 | Slurm 26.11 | Only the host |
|---|---|---|---|
| Which CPUs | CPU manager `static` policy | `--cpu-bind`, task/affinity plugin | keep interrupts, kernel threads and other tasks off them (`kernel-tuning.md`) |
| Whole cores | `full-pcpus-only` | `--hint=nomultithread` | `nosmt` |
| Memory node | memory manager `Static` | `--mem-bind=local` (Slurm built with libnuma) | huge page reservation, NUMA balancing |
| CPUs, memory and devices on one node | topology manager | locality-domain binding | correct NUMA reporting by the firmware |
| CPU quota | none for exclusive CPUs | cores confined by cgroups | |

The orchestrator places a process on CPUs the host has prepared; it does not isolate them.

## 2. Kubernetes

### Guaranteed QoS and the static CPU manager

- **Guaranteed** (pod QoS page): every container has a CPU and a memory request and limit,
  both greater than zero, and limit equal to request (requests default to limits when only
  limits are set).
- **CPU manager** (stable since 1.26): policies `none` (default) and `static`. Under
  `static`, "containers in Guaranteed pods with integer CPU requests" get exclusive CPUs,
  "enforced using the cpuset cgroup controller", and "CFS quota is not used to bound the
  CPU usage of these containers". Exclusivity is towards other pods only: "System services
  such as the container runtime and the kubelet itself can continue to run on these
  exclusive CPUs."
- The static policy needs a CPU reservation greater than zero (`--kube-reserved`,
  `--system-reserved` or `reservedSystemCPUs`/`--reserved-cpus`).
- Changing the policy on a node is a drain, a kubelet stop, deleting
  `/var/lib/kubelet/cpu_manager_state`, the change, and a restart; the same reset is needed
  when the set of online CPUs changes.

Static policy options (1.37):

| Option | Maturity | Effect |
|---|---|---|
| `full-pcpus-only` | GA (since 1.33) | whole physical cores only; a pod that cannot get them is put "in Failed state with the message SMTAlignmentError" |
| `strict-cpu-reservation` | GA (1.35) | no pod at all on the reserved CPUs (by default only Guaranteed pods with integer CPU requests stay off them, and Burstable or BestEffort pods "can use up the capacity of reservedSystemCPUs") |
| `prefer-align-cpus-by-uncorecache` | GA (1.36) | best effort: a container's CPUs share one last-level cache |
| `distribute-cpus-across-numa` | beta | spreads a multi-node allocation evenly |
| `align-by-socket`, `distribute-cpus-across-cores` | alpha | |

### Topology manager

- Stable since 1.27. Policies `none` (default), `best-effort`, `restricted`,
  `single-numa-node`; scopes `container` (default) and `pod`. The documentation calls `pod`
  scope with `single-numa-node` "specifically valuable for workloads that are latency
  sensitive".
- A pod that cannot be aligned under `restricted` or `single-numa-node` ends Terminated,
  and "the Kubernetes scheduler will not attempt to reschedule the pod": a Deployment or
  another controller must create a replacement.
- Known limitations: "The scheduler is not topology-aware", so a pod can be scheduled to a
  node and then fail there; and the kubelet does not enable the topology manager on nodes
  with more than 8 NUMA nodes unless `max-allowable-numa-nodes` (GA since 1.35) is set,
  which the 1.37 documentation does not recommend.

### Memory manager and huge pages

- Memory manager `Static` policy (stable since 1.32, Linux only): Guaranteed pods get
  memory and huge pages from the fewest NUMA nodes and feed hints to the topology manager.
  `reservedMemory` per NUMA node is required with `Static`, and the sum of reservations must
  equal the node's reserved memory (the documentation notes the `evictionHard` default of
  100Mi makes this obligatory).
- Huge pages: the node pre-allocates them (kernel command line, for example
  `hugepagesz=1G hugepages=2`; pages allocated after boot are reported only after a kubelet
  restart); a container requests `hugepages-2Mi` or `hugepages-1Gi` with requests equal to
  limits; the pod mounts an `emptyDir` with `medium: HugePages` (or `HugePages-<size>` when
  it uses more than one size). `shmget` with `SHM_HUGETLB` needs a supplemental group equal
  to `/proc/sys/vm/hugetlb_shm_group`.

### A pod for a latency-critical Rust service

Fragments, not applied. The kubelet configuration is the administrator's.

```yaml
# KubeletConfiguration fragment (node)
cpuManagerPolicy: static
cpuManagerPolicyOptions:
  full-pcpus-only: "true"
  strict-cpu-reservation: "true"
reservedSystemCPUs: "0-3"
topologyManagerPolicy: single-numa-node
topologyManagerScope: pod
memoryManagerPolicy: Static
```

```yaml
# Pod spec fragment: integer CPUs, requests equal to limits, huge pages, two capabilities.
containers:
  - name: matcher
    image: registry.example/matcher:1.0
    resources:
      requests: { cpu: "4", memory: 2Gi, hugepages-2Mi: 1Gi }
      limits:   { cpu: "4", memory: 2Gi, hugepages-2Mi: 1Gi }
    securityContext:
      capabilities:
        drop: ["ALL"]
        add: ["SYS_NICE", "IPC_LOCK"]
    volumeMounts:
      - { name: hugepages, mountPath: /hugepages }
volumes:
  - name: hugepages
    emptyDir: { medium: HugePages }
```

The capability names drop the `CAP_` prefix in a pod spec ("you must omit the CAP_
portion", security context task page). Logging and telemetry go in a
second container with a fractional CPU request, which runs in the shared pool and leaves
the exclusive cores alone. Inside the container the process checks what it got
(`linux-threads-and-timers.md` section 3) and pins each hot thread inside its mask.

## 3. Slurm 26.11

From the `srun` manual page:

- `--cpu-bind=[{quiet|verbose},]<type>` is "used only when the task/affinity plugin is
  enabled"; types include `cores`, `threads`, `sockets`, `ldoms` (NUMA locality domains),
  `map_cpu:<list>` and `mask_cpu:<list>`. `verbose` reports the binding before the task
  runs.
- **A multithreaded task gets one mask for all its threads**: "CPU binding is inherited
  from the parent of the process ... the multithreaded task should either specify or clear
  the CPU binding itself". Pin each hot thread inside the task's mask in the program.
- `--mem-bind=[{quiet|verbose},]local` binds memory to the task's node; it needs the
  task/affinity plugin and "Slurm to be built with libnuma support", and "the use of any
  type other than `none` or `local` is not recommended".
- `--hint=nomultithread` (task/affinity only) restricts tasks to one thread per core;
  `-S, --core-spec=<n>` reserves cores per node for system work.

```bash
# Not executed here. One task with 8 whole cores and local memory, bindings printed.
srun --ntasks=1 --cpus-per-task=8 --hint=nomultithread \
     --cpu-bind=verbose,cores --mem-bind=verbose,local ./matcher
```

## 4. KEDA 2.21, in outline

KEDA (v2.21.1, 2026-11-15, Apache-2.0) scales workloads on external events (queue lag,
Prometheus queries and many others). It scales between zero and one itself; "scaling from 1
to N replicas is handled by the Kubernetes Horizontal Pod Autoscaler". `ScaledObject`
defaults: `pollingInterval` 30 s, `cooldownPeriod` 300 s (applies "only when scaling to
0"), `minReplicaCount` 0.

For a latency-critical tier: a new replica starts cold. It must be scheduled, admitted by
the topology manager (which may reject it on that node), and must then lock, pre-fault,
pin and warm up before its first request; from zero, KEDA first notices the event on its
polling interval. None of that appears in the service's own latency histogram. Run the
hot tier at a fixed replica count sized for the peak, and let KEDA scale the throughput
tiers around it.

## 5. Terraform, in outline

Terraform (v1.17.3, 2026-12-02) describes infrastructure in configuration; `terraform plan`
shows the changes and `terraform apply` makes them. Its `LICENSE` is the Business Source
License with IBM as licensor for Terraform 1.6.0 and later. For latency, what it offers is
reproducibility of the host: the same instance type, placement and network configuration
in every environment. `apply` creates and destroys real, usually billed, infrastructure: the
user runs it after reading the plan.

## 6. Checklist

- Guaranteed QoS, integer CPUs, static CPU manager with `full-pcpus-only`,
  `single-numa-node` with `pod` scope, memory manager `Static`, huge pages requested.
- Host isolation for the CPUs the kubelet may hand out (interrupts, `nohz_full`, kernel
  threads); `reservedSystemCPUs` for everything else.
- The process logs its CPUs, nodes, limits and capabilities at start-up and refuses to run
  the hot path when they are wrong.
- In Slurm, `--cpu-bind=verbose,...` and per-thread pinning inside the task's mask.
- Autoscaling only for tiers whose cold start is acceptable and measured.
