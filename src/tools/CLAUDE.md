# Tools

- **Adding a tool.** Everything lives in `src/tools/`; `App` calls `tools::register` once, and `tools::register_calendar` when a Calendar login is configured, and `tools::register_web_search`, last, when a search server is.
  1. Implement `rig_agent::tool::Tool` with a typed `Args` struct carrying `#[serde(deny_unknown_fields)]`. `web_search` alone goes without: Gemma may add a `query`, which is dropped and never sent.
  2. Add `.tool(T)` to `tools::register`.
  3. Add `ToolRule::for_tool::<T>()` to `ALLOWED_TOOLS`. `registered_tools_match_the_allowed_list` fails if steps 2 and 3 disagree.
  4. A tool that writes or acts gets `.needing_approval()` and only proposes; Darren's "yes" or a tap carries it out (timers D4, `set_timer`).
  5. Write the description as when to call the tool and how to fill each argument, opening like `current_time`'s ("Use it for any question about ..."). What to say after the call goes in the tool's result. Gemma follows a "say ..." line in a description in place of calling the tool.
  6. Override `map_error` when an error's message tells the model what to say or fix. Rig 0.42's default sends the model a bare "failed", and Gemma then claims success.
  7. What only Darren's own words can say, such as a date or what to search for, is read from them by code and handed to the tool as a typed value in the run's `ToolContext` (`SaidDate`, `SearchSentence`). Gemma fills in such arguments badly.
  8. Run the model check (Verification) with Darren's example sentences.
