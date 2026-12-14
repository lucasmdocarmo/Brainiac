# Orchestrators: Kubernetes, Slurm, KEDA and Terraform for latency-sensitive C++

What a cluster manager decides for a latency-critical process (which CPUs, which memory nodes, which
devices, which cgroup limits), what it leaves to the host, and how the process checks at start-up
that it got what it asked for. Docker run options are in `virtualization-and-containers.md`
(section 4). Batch scheduling, queues, gang admission, Slinky, DRA and KEDA's batch use are in
`.claude/skills/low-latency-hpc-engineering/references/schedulers-and-clusters.md`; this file goes
deeper on placement for one latency-critical service and does not repeat that material.

Cluster, node and kubelet configuration, manifests, job submissions and infrastructure changes act
on shared systems: the user or the cluster's administrators decide and apply them. Nothing here was
applied to a cluster ("not executed here"); validate a manifest with a server-side dry run first.
Checked on 2026-11-30 against the Kubernetes documentation for 1.37 (kubernetes.io; latest patch
1.37.2, 2026-10-13), the `srun` manual page of Slurm 26.11 (slurm.schedmd.com), the KEDA 2.21
documentation (keda.sh; release 2.21.1), the Terraform documentation and the AWS provider's
resource pages (Terraform 1.17.2), the AWS EC2 user guide (placement strategies), and the READMEs of
Multus CNI (v4.3.2), the SR-IOV Network Device Plugin (v3.11.0) and SR-IOV CNI (v2.10.0). The C++
program was compiled without warnings with GCC 16.2 and Clang 23.1
(`-std=c++20 -Wall -Wextra -Wpedantic -Werror -pthread -O2`) and run on Compiler Explorer.

## 1. Who decides what

| Decision | Kubernetes | Slurm | Only the host can |
|---|---|---|---|
| Which CPUs the process may use | CPU manager `static` policy: exclusive cpuset for qualifying containers | `--cpu-bind`, `--exclusive`, `--hint`, task/affinity and task/cgroup plugins | keep kernel noise, interrupts and other tasks off those CPUs (`linux-cpu-isolation.md`) |
| Whole physical cores | `full-pcpus-only` policy option | `--hint=nomultithread`, `--threads-per-core=1` | disable SMT (`nosmt`) |
| Memory node | Memory manager `Static` policy (sets `cpuset.mems`) | `--mem-bind=local` (Slurm built with libnuma) | reserve huge pages, turn off automatic NUMA balancing |
| CPU, memory and devices on one NUMA node | Topology manager | `ldoms` binding, distribution options | expose the NUMA layout correctly (firmware settings) |
| Devices (NIC virtual functions, accelerators) | device plugins, Multus, SR-IOV CNI | GRES (generic resources) | create the virtual functions, bind drivers |
| CPU quota | quota on CPU limits, none for Guaranteed pods by default since 1.33 | cores confined through cgroups (`ConstrainCores`) | |
| Power and frequency | no setting in the documentation consulted | `--cpu-freq` request per job step | idle states, governor, firmware (`power-memory-firmware.md`) |

The pattern: the orchestrator places the process onto CPUs and memory that the host has prepared. It
does not isolate them. A pod with two exclusive cores on a host whose interrupts and kernel threads
still run on those cores has exclusive cores in name only.

## 2. Kubernetes: a pod that owns whole cores

### 2.1 Guaranteed QoS and the static CPU manager

- **Guaranteed** QoS needs, in every container of the pod, a CPU request and limit that are equal
  and greater than zero, and the same for memory. A pod that sets only limits gets requests equal to
  them.
- The CPU manager (stable since 1.26) has two policies: `none`, the default, and `static`. Under
  `static`, a container of a Guaranteed pod whose CPU request is an integer gets that many CPUs for
  itself, enforced through the cpuset controller. Every other container, including Guaranteed ones
  with fractional CPU, runs in the shared pool.
- **What "exclusive" means.** The documentation states that the container runtime and the kubelet
  can still run on those CPUs; exclusivity is only towards other pods. Kernel threads and
  interrupts are outside what the CPU manager controls: they are the host's business (next points).
- **CPU quota.** With the feature gate `DisableCPUQuotaWithExclusiveCPUs` (beta and on by default
  since 1.33) Kubernetes does not enforce CPU quota for Guaranteed pods; turning the gate off restores
  the old behaviour, a CFS quota equal to the limit. Read `cpu.max` inside the container rather than
  assuming (`thread-setup-cpp.md`, section 6).
- **Reserved CPUs.** The static policy needs a CPU reservation greater than zero.
  `reservedSystemCPUs` names an explicit list for operating-system and Kubernetes daemons. The
  documentation adds that moving system daemons, interrupts and timers onto that list needs a
  mechanism outside Kubernetes, and names TuneD as an example: that is the host isolation of
  `linux-cpu-isolation.md` (section 6 shows TuneD's `cpu-partitioning` profile).
- **Changing the policy** on a node is a drain, a kubelet stop, deletion of
  `/var/lib/kubelet/cpu_manager_state`, the configuration change and a restart; otherwise the kubelet
  refuses to start. The same reset is needed when the set of online CPUs changes. An administrator's
  procedure, listed so that its cost is known.

Static policy options in the 1.37 documentation:

| Option | Maturity | Effect for a latency-critical container |
|---|---|---|
| `full-pcpus-only` | GA since 1.33 | CPUs are allocated as whole physical cores; a pod that cannot be satisfied that way fails admission with `SMTAlignmentError`. Without it, two containers can get the two hardware threads of one core |
| `strict-cpu-reservation` | GA since 1.35 | No pod of any QoS class runs on `reservedSystemCPUs`. Without it, Burstable and BestEffort pods may use them and starve the host's daemons |
| `prefer-align-cpus-by-uncorecache` | GA, available from 1.36 (1.37 documentation) | Best effort: a container's CPUs share one last-level cache block |
| `distribute-cpus-across-numa` | beta | Spreads an allocation that needs several NUMA nodes evenly over them |
| `align-by-socket`, `distribute-cpus-across-cores` | alpha, hidden by default | Socket-boundary alignment; spreading hardware threads over cores |

### 2.2 Topology manager: CPUs, memory and devices from one NUMA node

- Policies (stable since 1.27): `none` (default), `best-effort`, `restricted`, `single-numa-node`.
  Scope: `container` (default; each container aligned separately) or `pod` (all containers of the pod
  aligned together, which the documentation recommends with `single-numa-node` for latency-sensitive
  pods whose containers communicate).
- With `restricted` or `single-numa-node`, a pod whose resources cannot be aligned is rejected at
  admission and ends in a Terminated state; the scheduler does not try it again. A Deployment or
  another controller has to create a replacement.
- **The scheduler is not topology-aware.** A pod can be placed on a node that then refuses it. That
  is a documented limitation, not a misconfiguration.
- By default the kubelet does not run the topology manager on a node with more than 8 NUMA nodes
  (`max-allowable-numa-nodes` raises the limit, at the operator's own risk according to the
  documentation). `prefer-closest-numa-nodes` (GA
  since 1.32) makes `best-effort` and `restricted` prefer NUMA nodes that are close to each other.
- It aligns only what a hint provider reports: CPUs need the static CPU manager, memory and huge
  pages the memory manager, devices a device plugin that reports NUMA topology.

### 2.3 Memory manager

The memory manager (stable since 1.32) with the `Static` policy (Linux only) gives Guaranteed pods
memory and huge pages from the fewest NUMA nodes possible, reports hints to the topology manager and
sets `cpuset.mems` for the container. It requires `reservedMemory` per NUMA node, and the sum of those
reservations must equal `kubeReserved` plus `systemReserved` plus the hard eviction threshold for
`memory.available` (100Mi by default); otherwise the kubelet reports an error at start-up.

### 2.4 Huge pages

- The node must reserve huge pages, normally on the kernel command line (`hugepagesz=` and
  `hugepages=`); the kubelet then reports them as `hugepages-2Mi`, `hugepages-1Gi` resources. Pages
  reserved after boot are reported only after a kubelet restart.
- A container requests them with request equal to limit (the default when only the limit is given),
  together with a CPU or memory request. They are not overcommitted.
- The pod mounts them through an `emptyDir` with `medium: HugePages` (or `HugePages-<size>` when it
  uses more than one size). An application that uses `shmget` with `SHM_HUGETLB` must run with a
  supplemental group matching `/proc/sys/vm/hugetlb_shm_group`.
- How the program maps and pre-faults them is in
  `.claude/skills/cpp-memory-allocators/references/os-memory.md`.

### 2.5 Network devices: device plugins, SR-IOV and Multus

- A **device plugin** advertises devices to the kubelet as an extended resource (a count, requested
  like CPU, with request equal to limit because extended resources are not overcommitted). A plugin
  that fills in `TopologyInfo` with the device's NUMA node lets the topology manager put the device
  on the same node as the CPUs.
- The **SR-IOV Network Device Plugin** discovers the virtual functions the host has created and
  advertises pools of them selected by vendor, device, driver or physical function. Resource names
  are `<prefix>/<name>` with `intel.com` as the default prefix; pools of VFs bound to `vfio-pci` serve
  user-space drivers (kernel bypass, `.claude/skills/cpp-low-latency-networking/references/kernel-bypass.md`).
  Its README lists creating the VFs as a prerequisite, and the SR-IOV CNI README calls it out of
  that plugin's scope: it is host work (`kernel-side-programming.md`, section 5).
- **Multus CNI** is a meta-plugin: a pod keeps its default cluster interface and gets additional
  ones, each described by a `NetworkAttachmentDefinition` and requested with the pod annotation
  `k8s.v1.cni.cncf.io/networks`. The **SR-IOV CNI** plugin configures an allocated VF inside the
  pod; its `NetworkAttachmentDefinition` names the device plugin's resource in the annotation
  `k8s.v1.cni.cncf.io/resourceName`.
- The result is a latency path that does not go through the cluster's overlay network: the
  management traffic stays on the default interface.

### 2.6 Privileges inside the pod

- `securityContext.capabilities.add` takes capability names without the `CAP_` prefix:
  `SYS_NICE` for real-time policies, `IPC_LOCK` for `mlockall` beyond the memlock limit. Dropping
  `ALL` and adding those two is the narrow form, as with Docker.
- `seccompProfile` types are `RuntimeDefault`, `Unconfined` and `Localhost`. A runtime's default
  profile can block system calls that low-latency code uses (Docker's blocks the io_uring calls,
  `virtualization-and-containers.md`); a `Localhost` profile that adds exactly those calls is the
  narrow change, and a security decision for the cluster's owners.
- `CAP_SYS_NICE` inside a container gives real-time priority on CPUs that the host may not have
  prepared for it. The rules of `linux-scheduling-and-realtime.md` (section 8) apply unchanged.

### 2.7 Fragments

```yaml
# Node: KubeletConfiguration fragment. Applied by the cluster administrator; not applied here.
apiVersion: kubelet.config.k8s.io/v1beta1
kind: KubeletConfiguration
cpuManagerPolicy: static
cpuManagerPolicyOptions:
  full-pcpus-only: "true"              # whole physical cores only
  strict-cpu-reservation: "true"       # no pod at all on the reserved CPUs
reservedSystemCPUs: "0-3"              # housekeeping CPUs; the host moves interrupts and daemons here
topologyManagerPolicy: single-numa-node
topologyManagerScope: pod
memoryManagerPolicy: Static
systemReserved:
  memory: "1Gi"
reservedMemory:                        # must sum to kubeReserved + systemReserved + evictionHard
  - numaNode: 0                        # (memory.available, 100Mi by default): 1Gi + 100Mi
    limits:
      memory: "1124Mi"
```

```yaml
# Workload: Pod fragment (a Deployment's template looks the same). Not applied here.
apiVersion: v1
kind: Pod
metadata:
  name: matcher
  annotations:
    k8s.v1.cni.cncf.io/networks: sriov-net-a        # a NetworkAttachmentDefinition (Multus)
spec:
  containers:
    - name: matcher
      image: registry.example/matcher:1.2.3
      resources:                                    # requests == limits, integer CPU: Guaranteed,
        requests:                                   # exclusive whole cores under the static policy
          cpu: "4"
          memory: "8Gi"
          hugepages-1Gi: "4Gi"
          intel.com/intel_sriov_netdevice: "1"      # resource name configured in the device plugin
        limits:
          cpu: "4"
          memory: "8Gi"
          hugepages-1Gi: "4Gi"
          intel.com/intel_sriov_netdevice: "1"
      securityContext:
        capabilities:
          drop: ["ALL"]
          add: ["SYS_NICE", "IPC_LOCK"]
      volumeMounts:
        - name: hugepages
          mountPath: /hugepages
  volumes:
    - name: hugepages
      emptyDir:
        medium: HugePages
```

Four CPUs here means four threads that each own a core: typically the hot thread, a second hot
thread or a spare, and the threads that must stay close to them. Logging, metrics and management go
to a second container with fractional CPU, which runs in the shared pool and leaves the exclusive
cores alone.

## 3. Checking the placement from inside the process

A pod or a Slurm step can be placed differently from what its manifest or job script asked for: an
option that is not enabled on that node, a policy that was changed, a site default. The process can
read what it actually got and log it, or refuse to start.

```cpp
// C++20
// Linux: report at start-up what the orchestrator or the batch system actually gave this
// process: its CPUs, whether they are whole physical cores (no hardware-thread sibling left to
// someone else), and which NUMA nodes the CPUs and the allowed memory belong to.
#include <sched.h>

#include <cctype>
#include <charconv>
#include <cstddef>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <map>
#include <optional>
#include <set>
#include <string>
#include <string_view>

namespace fs = std::filesystem;

// Parses the kernel's list format, "0-3,8-11" (the ABI document also shows blanks after commas).
[[nodiscard]] std::optional<std::set<int>> parse_cpu_list(std::string_view text) {
    std::set<int> values;
    while (!text.empty()) {
        const std::size_t comma = text.find(',');
        std::string_view item = text.substr(0, comma);
        text = comma == std::string_view::npos ? std::string_view{} : text.substr(comma + 1);
        while (!item.empty() && std::isspace(static_cast<unsigned char>(item.front())) != 0) {
            item.remove_prefix(1);
        }
        while (!item.empty() && std::isspace(static_cast<unsigned char>(item.back())) != 0) {
            item.remove_suffix(1);
        }
        if (item.empty()) {
            continue;
        }
        const char* const end = item.data() + item.size();
        int first = 0;
        const auto [after_first, first_error] = std::from_chars(item.data(), end, first);
        if (first_error != std::errc{}) {
            return std::nullopt;
        }
        int last = first;
        if (after_first != end) {
            if (*after_first != '-') {
                return std::nullopt;
            }
            const auto [after_last, last_error] = std::from_chars(after_first + 1, end, last);
            if (last_error != std::errc{} || after_last != end || last < first) {
                return std::nullopt;
            }
        }
        for (int value = first; value <= last; ++value) {
            values.insert(value);
        }
    }
    return values;
}

[[nodiscard]] std::optional<std::string> first_line(const fs::path& path) {
    std::ifstream file(path);
    std::string line;
    if (!file || !std::getline(file, line)) {
        return std::nullopt;
    }
    return line;
}

// Value of a "Key:<tab>value" line of /proc/self/status.
[[nodiscard]] std::optional<std::string> status_field(std::string_view key) {
    std::ifstream file("/proc/self/status");
    for (std::string line; std::getline(file, line);) {
        if (line.size() > key.size() && line.compare(0, key.size(), key) == 0 && line[key.size()] == ':') {
            const std::size_t value = line.find_first_not_of(" \t", key.size() + 1);
            return value == std::string::npos ? std::string{} : line.substr(value);
        }
    }
    return std::nullopt;
}

int main() {
    cpu_set_t mask;
    CPU_ZERO(&mask);
    if (sched_getaffinity(0, sizeof(mask), &mask) != 0) {
        std::puts("cannot read the affinity mask");
        return 1;
    }
    std::set<int> allowed;
    for (int cpu = 0; cpu < CPU_SETSIZE; ++cpu) {
        if (CPU_ISSET(cpu, &mask)) {
            allowed.insert(cpu);
        }
    }

    // Whole cores: every hardware thread of each core we may run on must be ours too.
    std::set<std::set<int>> cores;
    int shared_cores = 0;
    int unknown_cpus = 0;
    for (const int cpu : allowed) {
        const auto text = first_line("/sys/devices/system/cpu/cpu" + std::to_string(cpu) +
                                     "/topology/core_cpus_list");
        const auto siblings = text ? parse_cpu_list(*text) : std::nullopt;
        if (!siblings) {
            ++unknown_cpus;                 // sysfs not visible (some sandboxes) or unreadable
            continue;
        }
        if (cores.insert(*siblings).second) {
            for (const int sibling : *siblings) {
                if (!allowed.contains(sibling)) {
                    std::printf("cpu %d shares its core with cpu %d, which is not ours\n", cpu, sibling);
                    ++shared_cores;
                    break;
                }
            }
        }
    }

    // NUMA node of each CPU, from /sys/devices/system/node/node<N>/cpulist.
    std::map<int, int> node_of_cpu;
    std::error_code error;
    for (const fs::directory_entry& entry : fs::directory_iterator("/sys/devices/system/node", error)) {
        const std::string name = entry.path().filename().string();
        if (name.size() <= 4 || name.compare(0, 4, "node") != 0) {
            continue;                       // also "possible", "online", "has_cpu" and others
        }
        int node = 0;
        const char* const name_end = name.data() + name.size();
        const auto [parsed_end, parse_error] = std::from_chars(name.data() + 4, name_end, node);
        if (parse_error != std::errc{} || parsed_end != name_end) {
            continue;
        }
        const auto text = first_line(entry.path() / "cpulist");
        if (const auto cpus = text ? parse_cpu_list(*text) : std::nullopt) {
            for (const int cpu : *cpus) {
                node_of_cpu[cpu] = node;
            }
        }
    }
    std::set<int> cpu_nodes;
    for (const int cpu : allowed) {
        if (const auto found = node_of_cpu.find(cpu); found != node_of_cpu.end()) {
            cpu_nodes.insert(found->second);
        }
    }
    const auto memory_text = status_field("Mems_allowed_list");
    const auto memory_nodes = memory_text ? parse_cpu_list(*memory_text) : std::nullopt;

    std::printf("allowed CPUs: %zu, physical cores seen: %zu, CPUs without topology data: %d\n",
                allowed.size(), cores.size(), unknown_cpus);
    std::printf("NUMA nodes of those CPUs: %zu, memory nodes allowed: %s\n", cpu_nodes.size(),
                memory_text ? memory_text->c_str() : "unknown");

    // A latency-critical service would refuse to start, or start degraded and say so, on
    // anything but "whole cores" and "one node".
    const char* const core_verdict = unknown_cpus != 0  ? "core topology unknown"
                                     : shared_cores != 0 ? "SMT siblings shared with others"
                                                         : "whole cores";
    const char* node_verdict = "NUMA placement unknown";
    if (!cpu_nodes.empty() && memory_nodes) {
        const bool one_node = cpu_nodes.size() == 1 && memory_nodes->size() == 1 &&
                              memory_nodes->contains(*cpu_nodes.begin());
        node_verdict = one_node ? "CPUs and memory on one node" : "CPUs or memory span nodes";
    }
    std::printf("verdict: %s; %s\n", core_verdict, node_verdict);
    return 0;
}
```

Compiler Explorer's sandbox hides `/sys/devices/system/cpu/cpu<N>/topology` and
`/sys/devices/system/node`, so the run there printed `allowed CPUs: 2, physical cores seen: 0, CPUs
without topology data: 2` and `verdict: core topology unknown; NUMA placement unknown`: the path a
program takes when it cannot tell, which must not be reported as success. The list parser was
exercised separately on fixed inputs (`0-3,8-11`, `0-3, 8-11, 14,17`, an empty list, malformed
ranges) under AddressSanitizer and UndefinedBehaviorSanitizer with GCC 16.2.

- The files used: `core_cpus_list` (the CPUs that share a core; `thread_siblings_list` is its
  deprecated name), `/sys/devices/system/node/node<N>/cpulist`, and `Mems_allowed_list` in
  `/proc/self/status` (the memory nodes the cpuset allows).
- The affinity mask is the starting point for pinning each thread (`thread-setup-cpp.md`, section 2);
  the cgroup limits are read by the program in section 6 of the same file. Log both at start-up.
- The kubelet's PodResources API (its `List` endpoint) reports, from the node's side, the exclusive
  CPU IDs, the devices and their NUMA node for each container; a node agent can use it to
  cross-check what containers report about themselves.

## 4. Slurm: binding options (26.11)

The options below act only when the site runs the `task/affinity` plugin; confinement to the
allocated cores (`ConstrainCores=yes` in `cgroup.conf` with `task/cgroup`) is what keeps other jobs
off them. NUMA locality-domain binding and memory binding need Slurm built with libnuma. Which of
these a site enables is its decision; `srun --cpu-bind=help` and `--mem-bind=help` list what the
installed version accepts.

| Option | What the 26.11 manual says it does | For a latency-critical step |
|---|---|---|
| `--cpu-bind=[verbose,]cores` (also `threads`, `sockets`, `ldoms`) | generates masks binding tasks to cores, threads, sockets or NUMA locality domains | `verbose` prints each task's mask before it starts: keep it on |
| `--cpu-bind=map_cpu:<list>`, `mask_cpu:<list>` | explicit CPUs or masks per task, as Linux CPU IDs (the `lscpu -e` numbering), not Slurm's abstract IDs | honoured only when the step has every CPU of the node |
| `--cpu-bind=none` | no binding | the default when neither the site's configuration nor auto binding (an allocation equal to tasks times CPUs per task) selects one |
| `--mem-bind=[verbose,]local` | memory from the NUMA node of the task's CPUs | the manual advises against any type other than `none` or `local` |
| `--mem-bind=prefer` | a preference, not a requirement | |
| `--hint=nomultithread` | one thread per core (task/affinity only) | whole cores, like `full-pcpus-only` |
| `--threads-per-core=1` | at most one hardware thread per core in the task layout | |
| `-S, --core-spec=<n>`, `--thread-spec=<n>` | cores or threads per node reserved for system operations and not used by the job; implies `--exclusive` | a per-job housekeeping set, where the site allows it |
| `--cpu-freq=Performance` | asks for that governor on the step's CPUs, if the site lists it in `CpuFreqGovernors` | a request, ignored without task confinement; frequency and governor are reset when the step ends |

```bash
# Not executed here (needs a cluster). One task with 8 whole cores, memory from the local node,
# both bindings printed before the program starts.
sbatch --nodes=1 --ntasks=1 --cpus-per-task=8 --hint=nomultithread --exclusive job.sh
# job.sh:
srun --cpu-bind=verbose,cores --mem-bind=verbose,local ./matcher
```

- **A multithreaded task gets one mask for all its threads.** The manual says that binding is
  inherited from the parent, so a multithreaded task should set the binding of its threads itself.
  The C++ program pins each critical thread to one CPU inside the mask it was given
  (`thread-setup-cpp.md`, section 2) and never to numbers taken from the host.
- `SLURM_CPU_BIND=verbose` in the environment makes every `srun` report its binding;
  `SLURM_CPU_BIND_TYPE`, `SLURM_CPU_BIND_LIST` and the `SLURM_MEM_BIND_*` variables describe the
  binding to the task. The program in section 3 confirms it from the kernel's side.
- Slurm also manages GPUs and other generic resources, accounting and queues; those are in
  `schedulers-and-clusters.md` of the low-latency skill.

## 5. KEDA in outline (2.21)

KEDA scales Kubernetes workloads on external events. Its operator scales a workload between zero and
one replica itself and creates a Horizontal Pod Autoscaler, which it feeds with external metrics, for
one to N. Scalers exist for, among many others, Apache Kafka (consumer lag, `lagThreshold`),
RabbitMQ queues, Prometheus queries and Redis lists. Scaling to zero is not possible with CPU or
memory triggers, because without a pod there is no such metric. `ScaledObject` defaults:
`pollingInterval` 30 s, `cooldownPeriod` 300 s (it applies only to scaling to zero),
`minReplicaCount` 0. `ScaledJob` runs one Kubernetes Job per unit of work.

What that means for a latency-critical service:

- **A new replica starts cold.** It has to be scheduled, admitted by the topology manager (which
  can reject it on that node), pulled, started, and then do everything `thread-setup-cpp.md`
  section 1 asks for: lock and pre-fault memory, pin threads, warm up. From zero, the operator first
  notices the event on its polling interval. None of that time is visible in the service's own
  latency histogram; measure it separately, from event to first served request.
- **Exclusive cores are a finite pool per node.** Scaling out Guaranteed pods with integer CPUs
  needs free whole cores on a node with the right policies; otherwise new replicas stay pending or
  are rejected at admission.
- So the latency-critical tier runs at a fixed replica count sized for the peak (or with
  `minReplicaCount` above zero and the cold start measured and accepted), and KEDA scales the
  throughput tiers around it: consumers of queues, batch post-processing, back-testing jobs.

## 6. Terraform in outline

Terraform (created by HashiCorp; its `LICENSE` file names IBM as licensor and the Business Source
License 1.1 for version 1.6.0 and later; release 1.17.2 on 2026-11-11) describes infrastructure in
configuration files. Providers translate the configuration into calls to a platform's API;
`terraform plan` shows the changes it would make, `terraform apply` makes them after approval, and a
state file records what exists. `apply` creates, changes and destroys real, usually billed
infrastructure: the user runs it, after reading the plan.

For latency, what infrastructure as code gives is reproducibility: the same instance type, the same
placement and the same host image every time, so a measurement taken on one machine still describes
the next one. One example from a provider's documentation, AWS:

```hcl
# Not applied here. A cluster placement group and an instance started in it.
resource "aws_placement_group" "matching" {
  name     = "matching"
  strategy = "cluster"        # also "partition" and "spread"
}

resource "aws_instance" "matcher" {
  ami             = var.matcher_image   # an image with the host tuning already in it
  instance_type   = var.matcher_type
  placement_group = aws_placement_group.matching.name
}
```

- AWS describes a cluster placement group as a logical grouping of instances inside one
  Availability Zone, placed in the same high-bisection-bandwidth segment of the network, and
  recommends it for applications that need low network latency or high throughput between
  instances; for the lowest latency it advises an instance type that supports enhanced networking.
- Changing `placement_group` on an existing instance stops and restarts it (the provider's
  documentation). A plan that shows it is a planned outage.
- Other clouds have their own resources for placement and network devices, in their own providers'
  documentation; this skill has verified only the AWS ones above. Terraform does not tune the host
  it creates: boot parameters, isolation and power settings come from the image or the machine's
  configuration management, and they are measured on the result as in `verifying-isolation.md`.

## 7. Rules

1. Prepare the host first (isolation, interrupts, huge pages, power), then let the orchestrator place
   the process onto it. Orchestrator settings alone do not isolate anything.
2. Ask for whole cores on one NUMA node (`full-pcpus-only` and `single-numa-node`, or
   `--hint=nomultithread` and `--mem-bind=local`) and check at start-up that you got them; log the
   result, and refuse to start or report degraded mode when the placement is wrong.
3. Pin threads inside the mask the process was given. Never hard-code CPU numbers in code or images.
4. Keep the non-critical threads of a pod in a separate container in the shared pool, or on CPUs of
   the mask that are not used by the hot threads.
5. Do not autoscale the latency-critical tier on demand without measuring the cold start.
6. Re-run the measurements of `verifying-isolation.md` after a kubelet, Slurm, image or instance-type
   change: placement is configuration, and configuration drifts.

## Sources

Kubernetes documentation (kubernetes.io, fetched 2026-11-27 to 2026-11-30, release 1.37): Release
History; Control CPU Management Policies on the Node; Resource managers (concept page with the static
policy options); Control Topology Management Policies on a node; Control Memory Management Policies
on a Node; Manage HugePages; Pod Quality of Service Classes; Resource Management for Pods and
Containers; Reserve Compute Resources for System Daemons (`reservedSystemCPUs`); Kubelet
Configuration (v1beta1) reference; Device Plugins; Set the security context for a Pod; Feature Gates
(`DisableCPUQuotaWithExclusiveCPUs`, and its page in the kubernetes/website repository). Multus CNI
README and `docs/how-to-use.md`; SR-IOV Network Device Plugin README; SR-IOV CNI README
(k8snetworkplumbingwg repositories; release pages on GitHub). Slurm 26.11: `srun(1)`, CPU Management
User and Administrator Guide, Support for Multi-core/Multi-thread Architectures
(slurm.schedmd.com). KEDA 2.21 documentation (keda.sh): KEDA Concepts, Scaling Deployments,
StatefulSets and Custom Resources, ScaledObject specification; scaler pages for Apache Kafka,
RabbitMQ Queue, Prometheus and Redis Lists (kedacore/keda-docs); release pages on GitHub. Terraform:
"What is Terraform" (developer.hashicorp.com), `LICENSE` in the hashicorp/terraform repository,
release pages on GitHub; Terraform AWS provider: `aws_placement_group` and `aws_instance` resource
pages; AWS EC2 User Guide, "Placement strategies for your placement groups". Linux 7.3:
`Documentation/ABI/stable/sysfs-devices-system-cpu`, `Documentation/ABI/stable/sysfs-devices-node`,
`Documentation/filesystems/proc.rst` (`Mems_allowed_list`).
