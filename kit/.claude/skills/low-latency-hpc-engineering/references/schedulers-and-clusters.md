# Schedulers and Clusters: Slurm, Slinky, Kubernetes, KEDA

Where the performance work meets the resource manager. A perfectly tuned binary placed badly by the
scheduler is a slow job, and this is the layer where that happens. The node-level side (Kubernetes
CPU, Topology and Memory Managers, Slurm binding, container options) is covered with current
versions in `.claude/skills/cpp-os-kernel-tuning/references/orchestration.md`.

Submitting, cancelling or requeueing jobs, changing node or kubelet configuration and applying
manifests all act on a shared cluster: the user decides and runs them. The manifests below are
fragments to adapt, not complete files. Every option, field and API version below was checked on
2026-11-26 against the Slurm 26.11 manual pages, the Kubernetes documentation, and the Kueue, KEDA
and Slinky documentation; none of the manifests was applied to a cluster (that needs one), so
validate them with a server-side dry run before use. API versions move quickly: check what your
cluster serves (`kubectl api-resources`, `sinfo --version`).

## Contents

1. What a batch workload needs that a service does not
2. Slurm: the model
3. Slurm: affinity, GRES, and topology
4. Slurm job patterns that matter
5. Slinky: Slurm on Kubernetes
6. Kubernetes for compute: the resource model
7. Kubernetes: CPU manager, topology manager, hugepages
8. Kubernetes: devices and Dynamic Resource Allocation
9. Batch on Kubernetes: Kueue, Volcano, JobSet, gang scheduling
10. KEDA: event-driven autoscaling of compute
11. Choosing between Slurm and Kubernetes
12. Queue economics and utilization

---

## 1. What a batch workload needs that a service does not

```
SERVICE                            BATCH / HPC JOB
long-lived, elastic replicas       fixed-size, all-or-nothing allocation
partial capacity is useful         partial capacity DEADLOCKS (ranks wait for peers forever)
restart is cheap                   restart loses hours unless checkpointed
placement is a hint                placement is correctness-adjacent (topology, NUMA, GPU affinity)
autoscale on latency               "autoscale" means admit from a queue, not add replicas
fair share = requests/limits       fair share = accounting over node-hours across projects
```

Every mismatch in that table is a real production failure mode when a batch workload is run on
service-shaped infrastructure. **Gang semantics** is the one that bites first and hardest.

## 2. Slurm: the model

Slurm is an open-source cluster management and job scheduling system for Linux clusters. Releases
are numbered by year and month (for example 25.11); the documentation on slurm.schedmd.com in
November 2026 is that of 26.11. Check `sinfo --version` on the site, because options differ between releases. NVIDIA
announced its acquisition of SchedMD, Slurm's developer, in December 2025 and stated that Slurm
stays open source and vendor-neutral.

```
   sbatch/srun/salloc ──► slurmctld (controller: queue, priority, scheduling decisions)
                              │           └──► slurmdbd (accounting, associations, QOS, fairshare)
                              ▼
                          slurmd on each node  ──► slurmstepd per job step (cgroup-confined)
```

Core objects: **partitions** (queues with limits and node sets), **accounts/associations** (who may
use what), **QOS** (priority, preemption, limits), **fairshare** (usage-decayed priority), and
**reservations**.

```bash
sinfo -o "%20P %5a %10l %6D %6t %N"     # partition, availability, time limit, node count,
                                         # node state (compact), node names
squeue --me --start                      # my pending jobs with their expected start time
scontrol show job <id>                   # everything about a job, including the Reason field
sacct -j <id> --format=JobID,Elapsed,MaxRSS,AveCPU,State,ExitCode,NodeList
seff <id>                                # efficiency summary of a finished job (a contributed
                                         # script; not installed at every site)
sprio -j <id>                            # the factors that make up the job's priority
scontrol show node <n>                   # configured and allocated resources, node state
```

The `Reason` field in `squeue`/`scontrol show job` answers most "why is my job stuck" questions
directly: `Resources` (waiting for nodes), `Priority` (others ahead), `AssocGrpCpuLimit` (your
association's aggregate CPU cap), `ReqNodeNotAvail`, `Dependency`, `QOSMaxJobsPerUserLimit`.

## 3. Slurm: affinity, GRES, and topology

This is where performance is won or lost:

```bash
#SBATCH --nodes=8 --ntasks-per-node=2 --cpus-per-task=24
#SBATCH --gres=gpu:4 --gpu-bind=closest        # bind each task to the GPU(s) closest to it
                                               # (same as --tres-bind=gres/gpu:closest)
#SBATCH --distribution=block:block             # task-to-node and task-to-socket distribution
#SBATCH --hint=nomultithread                   # one thread per core: SMT siblings are not used
                                               # (needs the task/affinity plugin)
#SBATCH --exclusive                            # the allocation shares its nodes with no other job
#SBATCH --switches=1@30:00                     # at most 1 leaf switch; wait up to 30 min for it
                                               # (tree topology configured by the site)
#SBATCH --mem-bind=local                       # bind each task's memory to its own NUMA node
                                               # (task/affinity plugin, Slurm built with libnuma)

srun --cpu-bind=cores ./app                    # bind each task to cores
srun --cpu-bind=verbose,cores ./app            # also report the binding before the task runs —
                                               # use this once per new site
```

Check what actually happened rather than what was requested: `srun --cpu-bind=verbose` prints the
per-task affinity mask, and `numactl --show` / `hwloc-bind --get` inside the job confirm it. Wrong
binding is invisible in the code and costs performance.

The site's `topology.conf` (the switch hierarchy, one `SwitchName` line per switch) is what
`--switches` works from; without a tree topology the option has no effect.

Cgroup confinement (`cgroup.conf` with `ConstrainCores=yes`, `ConstrainDevices=yes`,
`ConstrainRAMSpace=yes`) is what holds a job to the cores, devices and memory it was allocated;
without it, a job can use resources it did not request and perturb its neighbours.

## 4. Slurm job patterns that matter

```bash
# Array jobs: thousands of independent tasks, one submission, one accounting entity
#SBATCH --array=0-999%50                 # 1000 tasks, at most 50 running at once

# Heterogeneous jobs: different node shapes in one allocation (e.g. 1 param server + 16 workers)
sbatch --ntasks=1 --cpus-per-task=8 : --ntasks=64 --gres=gpu:4 script.sh

# Preemption-safe long jobs: checkpoint on signal, requeue automatically
#SBATCH --signal=B:USR1@300              # SIGUSR1 to the batch shell 300 s before the time limit
#SBATCH --requeue
trap 'checkpoint_now; scontrol requeue $SLURM_JOB_ID' USR1

# Backfill-friendly sizing: a shorter, smaller job starts sooner.
# The backfill scheduler (SchedulerType=sched/backfill) starts a lower-priority job early when its
# run time and resources show it will not delay a higher-priority job, so an accurate (not
# maximal) --time lets a job fit into gaps.
```

State this explicitly whenever advising on queue wait: **over-requesting time or nodes delays
your own job**, because it removes the job from the gaps backfill could have used.

## 5. Slinky: Slurm on Kubernetes

Slinky (SchedMD's set of projects for running Slurm with Kubernetes) integrates the two worlds
rather than choosing:

| Component | What it does |
|---|---|
| **slurm-operator** | Kubernetes operator that runs a Slurm cluster as pods. Its custom resources (1.x releases) are `Controller`, `NodeSet`, `LoginSet`, `Accounting`, `RestApi` and `Token`; the earlier `Cluster` resource is defunct. NodeSets can scale to zero and be driven by a Horizontal Pod Autoscaler. Releases 1.0 to 1.3 require Slurm 25.11 or later |
| **slurm-bridge** | Runs Slurm as a Kubernetes scheduler: Slurm makes the scheduling decisions for selected Kubernetes workloads, so Kubernetes and Slurm workloads share one cluster |
| **Tooling** | Client library for the Slurm REST API, metrics exporter, Helm charts, container images |

Use it when an organization has Kubernetes as its platform standard but HPC-shaped workloads that
need Slurm's scheduling (gang semantics, topology awareness, fairshare accounting, preemption), and
does not want two physically separate clusters.

Practical caveat to raise: the operator's images and the site's Slurm version must be compatible;
check the version table in the operator's README before deploying.

## 6. Kubernetes for compute: the resource model

```yaml
resources:
  requests: { cpu: "8",  memory: "32Gi" }     # scheduling: what the scheduler reserves
  limits:   { cpu: "8",  memory: "32Gi" }     # enforcement: cgroup quota (CPU) / OOM kill (memory)
```

Three facts that determine performance:

1. **QoS class follows from requests and limits.** CPU and memory `requests == limits`, both set
   and greater than zero, for every container ⇒ **Guaranteed**; only containers of a Guaranteed
   pod with an integer CPU request get exclusive CPUs from the static CPU manager policy (the
   others run on the shared pool). Under
   node pressure `BestEffort` pods are evicted first, then `Burstable`, then `Guaranteed`.
2. **CPU limits throttle.** The CFS quota is enforced per period (100 ms by default). A pod with
   `limits.cpu: 2` has 200 ms of CPU time per period; 4 busy threads use it up in 50 ms and the
   pod is then stopped for the remaining 50 ms of the period. Check
   `/sys/fs/cgroup/cpu.stat` → `nr_throttled` (see `os-and-kernel-tuning.md` §7). For
   latency-sensitive workloads, prefer Guaranteed QoS with integer CPUs and static pinning over
   fractional limits.
3. **Memory limits kill; they do not throttle.** Exceeding `limits.memory` is an OOM kill, which for
   a distributed training job means losing every rank.

## 7. CPU manager, topology manager, hugepages

Node-level configuration (kubelet flags) that turns Kubernetes into an acceptable HPC host:

```yaml
# kubelet configuration
cpuManagerPolicy: static          # Guaranteed pods with integer CPU get exclusive cores
reservedSystemCPUs: "0-3"         # explicit CPU set for OS and Kubernetes system daemons
topologyManagerPolicy: single-numa-node    # CPU, memory, and devices from the SAME NUMA node
                                           # (alternatives: best-effort, restricted)
memoryManagerPolicy: Static       # also needs reservedMemory configured for the node
```

`topologyManagerPolicy: single-numa-node` is the setting that prevents the classic misplacement: a
pod with a GPU on NUMA node 1 and its CPUs on node 0, paying a cross-socket hop on every transfer.
With `restricted`/`single-numa-node`, the kubelet refuses the placement instead of silently
degrading - which is what you want.

Hugepages are a first-class resource and must be pre-allocated on the node:

```yaml
# fragment of a container spec
resources:
  limits:
    hugepages-2Mi: "8Gi"    # huge-page requests must equal limits (the default when only limits are set)
    memory: "16Gi"          # a memory or CPU request is required alongside huge pages
# fragment of the pod spec
volumes:
  - name: hugepage
    emptyDir: { medium: HugePages }
```

## 8. Devices and Dynamic Resource Allocation

The device-plugin model (`nvidia.com/gpu: 1`) expresses a *count* of opaque resources - no
attributes, no topology, no sharing semantics. **Dynamic Resource Allocation (DRA)** adds those:
its core APIs graduated to **GA in Kubernetes 1.34** as `resource.k8s.io/v1`. Whether a given
device is offered through DRA depends on its vendor's DRA driver being installed.

```yaml
# The DRA shape: claim a class of device with attributes, not a count of an opaque unit
apiVersion: resource.k8s.io/v1
kind: ResourceClaimTemplate
metadata: { name: gpu-with-nvlink }
spec:
  spec:
    devices:
      requests:
        - name: gpu
          exactly:                              # v1 nests the request under "exactly"
            deviceClassName: gpu.nvidia.com     # the class and the names below come from the driver
            selectors:
              - cel:
                  expression: >-
                    device.capacity["gpu.nvidia.com"].memory.compareTo(quantity("80Gi")) >= 0
                  # compareTo, isGreaterThan and isLessThan are the documented CEL quantity
                  # functions; the capacity name is whatever the driver publishes
---
# Pod references the claim
spec:
  resourceClaims:
    - name: gpu
      resourceClaimTemplateName: gpu-with-nvlink
  containers:
    - name: trainer
      resources:
        claims: [{ name: gpu }]
```

Objects to know: `DeviceClass`, `ResourceClaim`, `ResourceClaimTemplate`, `ResourceSlice` (what each
node's driver publishes). Debugging a pending pod means checking whether the driver published a
matching `ResourceSlice`, whether the claim was allocated, and whether quota (Kueue) admitted it.

Sharing modes for GPUs, with their honest trade-offs:

| Mode | Isolation | Use |
|---|---|---|
| Whole GPU | complete | training, latency-sensitive inference |
| **MIG** (predefined GPU instances) | memory and fault isolation between instances | multi-tenant inference, predictable QoS |
| **MPS** | kernels from several processes run concurrently on one GPU; made for processes that each leave the GPU underused, normally from one user | cooperative processes from one tenant |
| **Time-slicing** | none: NVIDIA describes it as trading MIG's memory and fault isolation for more sharers | dev/notebook namespaces; never for latency SLOs |

## 9. Batch on Kubernetes: Kueue, Volcano, JobSet, gang scheduling

The default kube-scheduler is pod-centric: it will happily admit 7 of your 8 ranks and let them wait
forever while holding resources. Distributed jobs need **all-or-nothing (gang) admission**.

| Project | Role |
|---|---|
| **Kueue** | Job-level queueing and quota: `ClusterQueue`, `LocalQueue`, `ResourceFlavor`, `WorkloadPriorityClass`. It decides when a job waits, when it is admitted (its pods may be created) and when it is preempted; a Job stays suspended until its quota fits. Supports cohorts (quota shared between queues), preemption and all-or-nothing scheduling. |
| **Volcano** | A Kubernetes-native batch scheduling system that extends the standard kube-scheduler (gang scheduling, queues, topology-aware scheduling). A CNCF incubating project. |
| **KAI Scheduler** | Open-source Kubernetes scheduler for AI workloads, first published by NVIDIA: batch (all-or-nothing) scheduling, hierarchical queues with fairness policies, topology-aware scheduling, DRA support. |
| **JobSet** | A Kubernetes-native API for managing a group of Jobs as a unit, aimed at HPC (for example MPI) and AI/ML training workloads. |
| **Kubeflow Trainer / MPI Operator** | Custom resources that generate the pods and the rank wiring: `TrainJob` in Kubeflow Trainer (the successor of Training Operator V1 and its per-framework jobs), `MPIJob` in the MPI Operator. |

```yaml
# Kueue: quota that a whole job must fit into before any pod starts
apiVersion: kueue.x-k8s.io/v1beta2      # v1beta1 on older Kueue releases
kind: ClusterQueue
metadata: { name: research }
spec:
  namespaceSelector: {}
  resourceGroups:
    - coveredResources: ["cpu", "memory", "nvidia.com/gpu"]
      flavors:
        - name: a100-nodes               # a ResourceFlavor with this name must exist
          resources:
            - { name: cpu,             nominalQuota: 2000 }
            - { name: memory,          nominalQuota: 8Ti  }
            - { name: "nvidia.com/gpu", nominalQuota: 128 }
---
apiVersion: batch/v1
kind: Job
metadata:
  labels: { kueue.x-k8s.io/queue-name: research-lq }
spec:
  suspend: true          # Kueue unsuspends when the whole workload fits
  parallelism: 8
  completions: 8
  # template: ...        (pod template omitted)
```

Also required for real multi-node performance: **PodAntiAffinity or topology spread** to control
placement, **node selectors** for the right instance shape, `PriorityClass` for preemption ordering,
`terminationGracePeriodSeconds` long enough to checkpoint, and RDMA/SR-IOV device plugins plus
`k8s.v1.cni.cncf.io/networks` (Multus) to attach the high-speed fabric that the default pod network
does not provide.

## 10. KEDA: event-driven autoscaling of compute

KEDA (a CNCF **graduated** project since August 2023) scales workloads from external signals
rather than CPU alone, and **scales to zero**. The Horizontal Pod Autoscaler can itself scale to
zero only on object and external metrics (`minReplicas: 0`, feature gate `HPAScaleToZero`, beta
and on by default since Kubernetes 1.37), never on CPU or memory utilization.

```yaml
apiVersion: keda.sh/v1alpha1
kind: ScaledObject
metadata: { name: inference }
spec:
  scaleTargetRef: { name: inference-deployment }
  minReplicaCount: 0
  maxReplicaCount: 40
  pollingInterval: 10                 # seconds; default 30
  cooldownPeriod: 120                 # seconds; default 300
  advanced:
    horizontalPodAutoscalerConfig:
      behavior:                       # tame flapping explicitly
        scaleDown: { stabilizationWindowSeconds: 300 }
  triggers:
    - type: prometheus                # the right trigger for GPU/queue-depth-driven scaling
      metadata:
        serverAddress: http://prometheus:9090
        query: sum(vllm:num_requests_waiting)
        threshold: "8"
    - type: kafka
      metadata: { bootstrapServers: "kafka:9092", consumerGroup: workers, topic: jobs, lagThreshold: "1000" }
```

```yaml
# ScaledJob: one Kubernetes Job per unit of work — the correct primitive for batch,
# because each item runs to completion instead of sharing a long-lived replica.
# (sketch: the container list and the queue URL are elided)
apiVersion: keda.sh/v1alpha1
kind: ScaledJob
spec:
  jobTargetRef: { template: { spec: { containers: [ ... ] } } }
  maxReplicaCount: 100                # the default
  triggers:
    - type: aws-sqs-queue
      metadata: { queueURL: ..., queueLength: "5", awsRegion: "eu-west-1" }
```

Design guidance:

- **Scale on the queue, not on CPU.** For inference, requests-waiting or time-in-queue predicts
  saturation; CPU utilization does not (a GPU-bound pod shows low CPU).
- **Scale-to-zero costs a cold start.** Model loading, CUDA context creation and warm-up all
  happen before the first request is served. Either keep `minReplicaCount: 1` for
  latency-sensitive paths or measure the cold start and state it.
- **KEDA scales pods; something must scale nodes.** A node autoscaler (Cluster Autoscaler,
  Karpenter) provisions the machines. On GPU nodes the time to provision a node (image pull,
  driver, device plugin) must be in the latency budget: measure it.
- **KEDA is not a gang scheduler.** For distributed jobs, KEDA plus Kueue: KEDA reacts to demand,
  Kueue guarantees all-or-nothing admission. Using KEDA alone for multi-pod training produces the
  partial-admission deadlock described in §1.
- GPU-utilization triggers need the metric to reach KEDA from outside: a per-node exporter (for
  example NVIDIA's DCGM exporter) scraped by Prometheus, read through the `prometheus` trigger.

## 11. Choosing between Slurm and Kubernetes

| Prefer **Slurm** when | Prefer **Kubernetes** when |
|---|---|
| Tightly-coupled MPI at scale; topology-aware placement is required | Services and batch coexist; the org standard is cloud-native |
| Fairshare accounting across projects, long queues, backfill economics | Heterogeneous microservice + inference + batch mix |
| The site already runs it (most HPC centres) | Elastic cloud capacity, spot/preemptible fleets, per-team quota via Kueue |
| Users expect `sbatch`, modules, and site software stacks | CI/CD, GitOps, and container-native operations matter more |
| | You need scale-to-zero and event-driven scaling (KEDA) |

Converged options exist and should be named rather than treated as exotic: Slinky (Slurm inside
Kubernetes), slurm-bridge (Slurm scheduling Kubernetes pods), and vendor-managed offerings that
present a batch API over either. The decision is usually organizational, not technical - say so
instead of pretending there is a universal winner.

## 12. Queue economics and utilization

The scheduling trade-off that every cluster owner eventually faces:

```
  wait time
      ▲
      │                          ╱   at high utilization, queue wait grows without bound:
      │                        ╱     in a single-server queue W ∝ ρ/(1-ρ)
      │                    ╱         (see latency-budgets-and-tails.md)
      │            ╱╱╱
      │────────                   ← low utilization: short waits, idle capacity
      └────────────────────────►  utilization ρ
```

Consequences worth stating to a stakeholder who wants "100% utilization":

- Targeting very high node utilization means long, high-variance queue waits. That is a legitimate choice
  for a capability machine with a long-horizon workload, and a bad one for interactive research.
- **Backfill converts small, short, well-estimated jobs into free throughput.** Encourage accurate
  `--time` and small-job flexibility; it improves everyone's wait, not just the submitter's.
- Preemptible/spot capacity plus checkpointing is the cheapest way to raise effective utilization
  without raising wait time for high-priority work - provided the checkpoint interval is chosen with
  the Young/Daly formula (see `parallel-and-distributed-hpc.md` §10).
- The metric to report is not utilization but **useful node-hours**: a job that ran at 8% of roofline
  on 512 nodes consumed the cluster and produced very little. Efficiency auditing (`seff`, per-job
  FLOPS/bandwidth counters) is a scheduling concern, not just a developer one.
