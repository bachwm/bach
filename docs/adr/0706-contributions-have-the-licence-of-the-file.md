# 0706: Contributions have the licence of the file they change

Status: Accepted

## Context

ADR 0540 kept contributions from outside closed. Its draft rule asked every contributor for a written agreement that lets the project's owner license their work under other terms too. Such an agreement keeps people away, and Bach needs them: its reliability depends on hardware and habits that no single person has.

## Decision

1. **Bach takes contributions from everyone.** `CONTRIBUTING.md` says how.
2. **A contribution has the licence of the file it changes,** and its author keeps the copyright. A new file has the licence that ADR 0540 gives to its place.
3. **There is no other agreement.** Nobody signs anything, and the project gets no right to license a contribution under other terms.

This replaces point 5 of ADR 0540. The licences themselves stay as they are.

## Consequences

- Once Bach holds the work of others, a separate licence for the whole of it, or a change of its licence, needs the agreement of everyone whose work is in it.
- A person can contribute with nothing but a pull request.

## In plain words

Anyone can send a change to Bach. They keep the rights to their work and share it under the same licence as the rest. The price is that the project can no longer decide alone to put Bach under another licence.
