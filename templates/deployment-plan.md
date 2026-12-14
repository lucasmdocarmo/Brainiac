<!--
Use this template before any change to a running environment: a release, an infrastructure
change, a data migration. The plan is written and authorized first, and nothing in it is applied
while it is being written. How to fill it: copy the text below this comment, replace every <...>,
keep the headings, and delete this comment. Fill "Evidence" only after the deployment ran, from
what was observed. Put references to credentials (a vault path, a secret name) and never a
credential itself. The engine does not deploy anything (planned, not built: BRC-055 and BRC-056);
this plan is written and carried out by people.
-->

# Deployment plan: <the environment, for example staging-eu>

- Status: <draft | validated | authorized | applied | verified | failed | outcome-unknown>

## Identity and scope

- Project and repository: <the project, and the repository it is built from>
- Candidate and release artifact digest: <the commit, and the digest of the artifact to deploy>
- Environment, account, region and cluster: <exactly where it goes>
- Existing deployment adapter and configuration digest: <the tool the project already deploys with, and the digest of its configuration>
- Credentials: <references only: where the credential is kept, never its value>

## Proposed changes

- Infrastructure and application diff: <the exact change, as the deployment tool reports it>
- Migration order: <the steps in order, and which ones cannot be undone>
- Dependencies: <what must already be deployed or available>
- Affected services and data: <what is touched, and who uses it>
- Expected resource and cost implications: <what is known; "unknown" where it is not>
- Preflight results: <the dry-run or validation output, with its date>
- Provisioning during planning: <"none"; writing this plan creates no resource>

## Authorization

- Grant: <reference to the approval that covers exactly these changes, this artifact and this environment>
- Expiry and revocation: <when the approval ends, and what withdraws it>
- Invalidation: <confirm that a changed artifact or target makes the approval void>

## Apply, health and recovery

- Operation identifiers: <one identifier per operation, so that a repeated request is recognised>
- Idempotency and reconciliation: <what happens if an operation is sent twice, and how the real state is read back>
- Deadlines: <the time limit of each step>
- Health criteria: <the observations that mean "healthy", with thresholds>
- Rollout progression: <the stages, and the condition for moving to the next one>
- Rollback or forward recovery: <how to return to the old state, or how to repair forward when return is impossible>
- Data-loss limits: <what may be lost in the worst case, and what may never be lost>
- Unknown outcomes: <how the external state is inspected after a timeout, before anything is retried>

## Evidence

Fill this section after the deployment, from what was observed.

- Operations performed: <each operation with its identifier and time>
- Target responses: <what the environment answered>
- Artifact identity: <the digest that is actually running>
- Health observations: <the measured values against the health criteria>
- Recovery results: <what happened if a rollback or recovery was exercised; "not exercised" otherwise>
- Basis of the claim: <the observation that shows the deployment is healthy; a passing local test or an accepted request is not enough>
