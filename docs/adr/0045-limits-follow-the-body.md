# Work limits follow from the size of a body

Generated clients bound the size of a body and, separately, the steps of parsing, validating and converting it. The step limits had their own defaults, mostly 100,000, and a response of 40 KB could exceed one: against one real server 21 of 99 calls failed on valid answers. The body is now the only limit that a caller meets. It is 32 MiB in every SDK, and the default of every step limit is 128 Mi steps, more than ordinary schemas take for a body of that size (about three steps per byte). The step limits still end work that grows faster than its input, such as a schema that branches again at every level ([ADR 0021](0021-three-validation-outcomes.md)).

## Considered Options

- No step limits: rejected. A description can come from someone else, and a few hundred bytes of schema can ask for more steps than any machine finishes.
- Count the steps allowed from the size of each body: rejected for now. It ends hostile work sooner, but every runtime would need another counter, and the deadline of a call ends it as well.
- Keep 8 MiB for a body: rejected. Real servers answer some list calls with more, and other clients have no limit at all.

## Consequences

A client may hold a 32 MiB answer in memory. Programs that can't afford that lower the limit in the client's options.
