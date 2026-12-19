# One plan and model picker (#908, #1244)

The approved design is `docs/design/agent-picker/` (Blocks frames). These are the app's own views drawing it:
`Sources/CooeeUI/AgentPicker.swift` and `AgentPickerParts.swift`, fed by `Sources/CooeeUI/Fixtures/AgentPickerFrames.swift`.
`Tests/CooeeUITests/Frames/AgentPicker.swift` checks each PNG; `COOEE_RECORD=1 swift test --filter AgentPickerFrames` in
`apple/` rewrites them (Modern, farm dark and light; the Mac at 1440 × 860 pt, iPhone at 402 × 874 pt, both at 2×).
Agent names and icons are fixtures in the shape shed serves them; the models are illustrative.

| PNG | shows |
|---|---|
| `mac-picker-*` | The Mac panel: a rail of plan icons (Your Claude plan picked, Your ChatGPT plan, an agent with no plan and no icon from shed so a plain ◇), then **Signed out** with Your Gemini plan greyed, whose tap is Sign in. **Your Claude plan** with search and the models by their own names, **Default** carrying the `default` badge. Cancel and Done (Return) under the list. |
| `mac-switched-*` | The same panel just after a tap on Your ChatGPT plan: its models in place, Default picked. |
| `phone-picker-*` | The iPhone sheet **Analyst's model** (Cancel / Done): plan chips across the top, Your Gemini plan as a greyed row with **Sign in to use** and **Sign in**, then **Your ChatGPT plan** with search and its models. |

No harness, effort or raw model id shows anywhere: a persona keeps the effort it has.
