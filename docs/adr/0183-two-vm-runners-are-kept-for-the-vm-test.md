# 0183: Two VM runners are kept for the VM test

Status: Accepted

## Context

The CI machine has four runners labelled `bach-vm` for every job that starts a VM: the VM test of every pull request, the four parts of the planted VM bugs (ADR 0103) and the long run (ADR 0046). On Dec 20 the planted VM bugs left pull requests and now run after a merge to `main` and every night (ADR 0180). One such run still takes all four runners, for up to 30 minutes, and a pull request's VM test then waits behind it. That morning every VM runner was busy with planted parts while the VM tests of three pull requests waited, which breaks the rule that the checks of an ordinary pull request take less than three minutes.

## Decision

- **`vm-1` and `vm-2` keep the label `bach-vm`**, and only the VM test of `ci.yml` asks for it.
- **`vm-3` and `vm-4` get the label `bach-vm-slow` instead**, and the planted VM bugs and the long run ask for it.
- So a slow job can hold at most two VM runners, and two are always left for the VM tests of pull requests.

## Consequences

- The four planted parts now run two at a time, so a run of every planted VM bug takes about twice as long as before. Nobody waits for it: it runs after a merge, at night or by hand.
- A long run holds one of the two slow runners for its whole length. While one runs, the planted parts run one at a time. Two long runs of different lengths can run at once (ADR 0046 gives each length its own concurrency group); they then hold both slow runners and the planted parts wait for one of them to end.
- Two VM tests can run at once; a third waits for one of them.
- The labels live on GitHub, not in the repository.

## In plain words

Four machines run the jobs that start a virtual machine. One slow check, the planted VM bugs, could take all four for half an hour, and the quick VM test of a pull request had to wait for it. Now two of the four only run the quick VM test, and the slow checks share the other two. The slow checks take longer, but they run after a merge or at night, when nobody waits for them.
