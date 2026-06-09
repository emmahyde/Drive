1. Why are you building this? (privacy / own-the-stack / relicense or commercialize / learning / other) — this most shapes the PRD.
 > privacy & learning - there is no reason something like this couldn't exist, but things like cmux or whatever are not good enough.
2. Who reads these docs — just you, a team, or future OSS contributors?
> Just me, for now, but also documenting how we went about it and our clean-room methodology.
3. Any hard constraints — timeline, must-have features, target license for the result.
> must have: the terminal itself and its dynamic integration with the AI, the commands and features around the actual panel interaction, QOL around switching in and out of an agent chat, and control over secrets etc. are all high priority. Integrating with claude code, codex, and pi with the same quality are all high priority. Inheriting and seamlessly working with existing config and authorizations is high priority. MCP should be first class concept and support everything that the MCP protocol supports today (whether or not the LLM APIs do yet.)
4. Where should the doc files live? (default: a new docs/ dir in a project folder — what do you want to call the project?)
> docs/, I've already instantiated it for you with a copy of this response.
- Fork-and-strip looks highly tractable — it's seam-cutting at a handful of injection points, not untangling code woven through the whole app. Core to keep is ~22 crates; only warpui/warpui_core are MIT, everything else (terminal, AI, persistence) is AGPL
> What are the tradeoffs of using the AGPL license vs. clean-rooming it?
- Clean-room remains a far larger lift, but the same seam map tells you precisely what to exclude from a reimplementation.
> yes, thank you, please feed this into the response to the prior

- Goal — a local-first, privacy-respecting terminal derived from Warp, where the only outbound traffic is to the LLM provider(s) and MCP servers you configure. Nothing to Warp, no analytics, no auth, no sync, no crash-reporting, no autoupdate
- Posture — fork-and-strip; stays AGPL-3.0; source published. No clean-room.
- AI — bring-your-own-key, calling providers directly.

Did I get that right?

> Let's review answers to the above, then I'll answer the next ones.

If so, I want to elevate your "ensure nothing is sent except LLMs/MCPs" from a deletion into an enforced, testable invariant — because "we removed the telemetry code" is weaker than "the binary cannot reach any host outside an allowlist." That's a headline ADR: a single egress chokepoint allowlisting only user-configured LLM + MCP endpoints, build-time exclusion of the network crates, and an audit test that fails on any other host. The network map (still running) will hand us the definitive egress inventory to build that allowlist — known emitters so far are Warp's GraphQL backend, Firebase, RudderStack, Sentry, autoupdate, cloud sync, and remote_server; net-map will confirm nothing sneakier (asset CDNs, LSP/Node downloads, link previews). MCP, note, can be local stdio (zero network) or a remote server you point at — both fit your rule since they're your choice.

Two smaller forks remain before I scaffold the docs. I'll hold them until you confirm the frame above, but you can pre-answer:

AI scope — rebuild Warp's built-in agent for BYOK-direct (most faithful to Warp), and/or support BYO-CLI agents (Claude Code / Codex / Gemini CLI as subprocesses — they bring their own LLM, also satisfies your invariant), and/or a generic OpenAI-compatible/local (Ollama) endpoint?
Platform + fidelity — macOS-first (Metal, the most complete path) or all-desktop; and core-terminal-+-AI MVP or full local parity (workflows, notebooks, themes, completions)?
