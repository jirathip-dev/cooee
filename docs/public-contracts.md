# Public API contracts

## Event delivery and recovery

- Check cancellation before each listener callback. One network chunk can
  contain several messages and cancelling the task takes effect only when
  execution next yields. A synchronous wait for a Swift callback can deadlock
  the thread that issued the cancellation.
- Keep the listener on the paired-device path. Opening a connection during
  pairing gives the new device access only to the pairing flow while its
  request is pending.
- Recover the tail of a crash log before appending to it. A complete JSON
  record may be missing only its newline. Keep that record and separate it
  from the next one. Discard only an incomplete final record.
- Swift owns the live layer supplied to the renderer. The surface retains
  that layer for as long as it needs it.

## [`crates/cooee-agents/src/agents/home.rs`](../crates/cooee-agents/src/agents/home.rs)

**`hold`, `Home::hold`**

One lock for each bot, `agents/<id>.lock`: beside its folder, not in it, so archiving or deleting the folder never moves
the lock from under a waiting save. Saves of the bot's three files, its `rules.toml`, its notes, its work logs and its
skills, an approved access card, archive, restore, delete and creation all take it. `Home::hold` also checks that the folder is still the one `home`
found. A change that waited while its bot was archived, deleted or replaced by another of the same id is `NotFound`, and
changes nothing. A bot brought back from the archive is still the same one. An id too long for `<id>.lock` to be a file
name (over 250 bytes) uses `agents/.<the id's SHA-256>.lock`.

Never wait for it while holding a chat (`Live`) or the routines' file: a delete holds the bot and then waits for both.
`memory::notes`, which a routine's start reads, uses `Home::try_hold` for that reason.

**`home`, `Home::gone`**

A `Home` keeps its folder open, so no new folder can pass for it. All `Home`s of one folder share one open file, so the
cards that wait on a bot cost one between them. `Home::gone` is true once the folder is at neither `agents/<id>` nor
`agents/.archive/<id>`. The server's `watch` then drops the cards that wait on it, as it does those of a closed chat,
and each card says why.

## [`crates/cooee-agents/src/agents/remove.rs`](../crates/cooee-agents/src/agents/remove.rs)

**`remove`**

Deletes the folder and what `first` drops (the server's is the bot's routines) under one hold of the bot. An error means
both are still there:

1. It refuses one that isn't the bot asked for, Chief, a folder `chief` whose `agent.toml` can't be understood, and a
   folder with a part that can't be written to.
2. It moves the folder to `agents/.deleted-<random>`, a name of this delete's own beside it, where no list reads it. No
   folder is opened or emptied for that, so a link there is never followed and what an earlier delete left stays. When
   the move fails, nothing has changed.
3. It runs `first`. When that fails, the folder is moved back.
4. It deletes the moved folder. The bot is gone by then, so files that won't go are logged with their place and stay
   there.

A crash between 2 and 3 leaves the whole bot in `agents/.deleted-<random>`, with its routines kept. Nothing deletes that
folder later: move it back to `agents/<id>` to have the bot again.

## [`crates/cooee-agents/src/agents/save.rs`](../crates/cooee-agents/src/agents/save.rs)

**`make`**

The one way to make a bot's folder, for the apps, `cooee agent add`, setup's starter bots and Chief. Two of one id at
once give one bot and one `AlreadyExists`. `agent.toml` is written last, so nobody reads or edits half of one.
Setup gives it files that are final (`on_agent`), so a starter bot is never changed again after it can be seen.

**`save_in`**

`save` for an edit of the very bot `home` found. An approved Character or Instructions card uses it with the version the
card was made from, so it is refused after any change to the bot's three files, or when another bot has the id.

**`save`**

Only a missing file counts as empty. One that is there but can't be read (no permission, not UTF-8, a link to a missing
file) refuses the save before anything is written, so its text is never replaced with nothing. `rules.toml` and
`config.toml` are saved by the same rule (`disk::text`).

## [`crates/cooee-base/src/disk/patch.rs`](../crates/cooee-base/src/disk/patch.rs)

**`patch`**

A key in the file that neither `was` nor `now` names stays, in a `[table]`, an inline table and each row of a list. A
row is found again by its `id`, `server` or `agent`, then its `account`, never by its place: a row taken out takes only
its own keys with it. A row written as a list (`['gh', ['read']]`) stays as written until it changes, then gets named
keys. A change that would drop a value in such a list that no key names is refused, and the file is left alone. Each
known key accounts for one value, so an extra value that repeats a known one (`['gh', [], 'main', 'gh']`) is refused too.

## [`crates/cooee-agents/src/logins.rs`](../crates/cooee-agents/src/logins.rs)

- `LoginError::Refused` — cooee refused it. The text says why.

- `LoginError::Shed` — shed refused it.

## [`crates/cooee-agents/src/mail.rs`](../crates/cooee-agents/src/mail.rs)

- `Backend::mails` — Every mail, newest first.

- `Backend::open` — Mail `id`'s text, marked read.

- `Backend::send` — Sends `text` to `to` under `subject`.

## [`crates/cooee-agents/src/memory/guard.rs`](../crates/cooee-agents/src/memory/guard.rs)

- `By::Owner` — The owner, from the app.

- `By::Persona` — A persona, through its `remember` tool.

## [`crates/cooee-agents/src/provider/home.rs`](../crates/cooee-agents/src/provider/home.rs)

**`own_home`**

A persona's own config folder `run/home` (#909) and the variable pointing the agent at it, by shed's `record`: its `login_share` linked or copied from the owner's `default_folder` under `owner`. None where the record names no such folder or the sign-in isn't all files there. Errors making it.

## [`crates/cooee-agents/src/providers/codex.rs`](../crates/cooee-agents/src/providers/codex.rs)

**`Codex`**

Codex: the brief as developer instructions and its built-ins off through `CODEX_CONFIG`. Its global files stay out by its own config home (#909). Codex-acp titles an MCP call `mcp.<server>.<tool>` and a command with its shell prefix stripped.

## [`crates/cooee-agents/src/rules.rs`](../crates/cooee-agents/src/rules.rs)

**`load`**

The rules in `home`. With no file, the starter rules of a persona working in `folder`. A file that can't be
read (not UTF-8, no permission) or doesn't parse fails closed: no rules and `Asks::All`, so every action
asks, and the error is logged.

## [`crates/cooee-agents/src/skills/known.rs`](../crates/cooee-agents/src/skills/known.rs)

**`Known`**

What a bot is told of its skills (#185): each name and when to use it. A session is told at its start, and `Thread::skills` keeps the mark of what it was told. A skill added, changed or removed changes the mark, so the next message starts with the new list, once. The new mark is kept only when that message is. A command such as `/compact` goes as it is, and the message after it brings the list. A lent bot is told nothing.

## [`crates/cooee-agents/src/skills/shelf.rs`](../crates/cooee-agents/src/skills/shelf.rs)

**`folder`, `change`, `stock`**

`folder` gives a bot's skills to read. The two that write hold the bot (`Home::hold`), so a skill never lands in a bot
that was deleted or replaced. `stock` is for a library's add and update, which fetch with git: it runs them first on a
copy, with the bot free, and keeps what git said. It then runs them on the bot with only that. One that needs more by
then, because its skills changed meanwhile, is refused, and the owner tries again.

## [`crates/cooee-auth/src/pairing/gate.rs`](../crates/cooee-auth/src/pairing/gate.rs)

- `Pass::Open` — A call that needs no device.

- `Pass::Paired` — A paired device's.

- `Pass::Unpaired` — An unpaired device drawing the pair screens.

- `Pass::Asking` — A new device following its open request (its claim).

- `Pass::Refused` — Refused, with its HTTP status and the reason.

## [`crates/cooee-base/src/bytes.rs`](../crates/cooee-base/src/bytes.rs)

**`write_private`**

Replaces `path` with `bytes`, mode 0600: a temp file of its own (its whole name plus process and write, so
concurrent writers and same-stem files never share one) fsynced and renamed over it. A failed write leaves no
temp file behind.

**`write_inside`**

`write_private` that never makes the folder: `NotFound` when it is gone. The saves of a bot, of its rules and of an
approved card use it, so one that meets an archive or a delete partway doesn't bring the folder back.

**`create_private`**

Makes a file, mode 0600, only where nothing is: a file, a folder or a link, even to a missing file, is `AlreadyExists`.
`cooee install` makes `config.toml` with it, holding its lock.

**`lock_file`**

Opens the lock beside `path` (`lock_of`), owner-only, to be locked. An older, wider one is narrowed. One this
user can't narrow (another user's) is used as it is, since locking it needs no more. It stays: removing it
while another process waits on it would let a third lock a fresh file.

**`locked`, `locked_inside`**

Hold that lock until the returned file is dropped, so a read, a change and a write are one step for every thread and
process. Every writer of `config.toml` takes it, the CLI too. A save that calls another save of the same file waits on
itself forever. `locked_inside` is `NotFound` when the folder is gone and never makes it.

**`SYNCS`**

Whether a write reaches durable storage before it is told done: always in a release. Unit tests skip the
physical `F_FULLFSYNC` flushes, this crate's by `test`, the crates above it by the `unsynced` feature of their
dev builds.

## [`crates/cooee-base/src/toml_text.rs`](../crates/cooee-base/src/toml_text.rs)

**`toml_table`**

Skips null and empty-string values. `false` and `[]` are kept: a default may be `true` or "all"
(`consolidate.on`, `tools`).

## [`crates/cooee-birds/src/headless.rs`](../crates/cooee-birds/src/headless.rs)

**`BirdsError::Simulator`**

wgpu 31's Metal backend aborts the process on the iOS Simulator (its render-ICB probe at device open calls
an API the Simulator asserts on), so the birds refuse there instead of crashing the app.

## [`crates/cooee-birds/src/render.rs`](../crates/cooee-birds/src/render.rs)

**`BirdRenderer`**

The bird and waveform pipelines for one target format.

Output is premultiplied alpha on a transparent clear, in display-encoded (non-sRGB) values, so pick a
`*Unorm` format such as `Bgra8Unorm` (the reference) or `Rgba8Unorm`.

## [`crates/cooee-connectors/src/connectors/credential.rs`](../crates/cooee-connectors/src/connectors/credential.rs)

**`signout`**

Waits for a token refresh under way, then removes and revokes the newest token. A refresh, a sign-in's save and a
sign-out take one lock, and a refresh saves its token only while the account still exists, so none undoes another.

A keychain item names the sign-in it came from (`sign_in`), the same as its account's in `connectors.json`. A token is sent,
refreshed or revoked only for that sign-in. While a new sign-in is saved the two differ: a call waits for the save, then says
the account changed. When the account can't be saved, the token before it is put back; a token left with another sign-in's
account needs a new sign-in. An item and an account from before this field name none, and match.

## [`crates/cooee-connectors/src/connectors/net.rs`](../crates/cooee-connectors/src/connectors/net.rs)

- `Net::fetch` — `method` on `url` with `headers` (`Name: value`) and `body`: the whole answer.

- `Net::stream` — As `Net::fetch`, the answer streamed.

- `Stream::stop` — Ends the stream from any thread, also while its reader waits for a line: the lines end and the
  connection is closed. Calling it again does nothing.

## [`crates/cooee-connectors/src/connectors/rpc.rs`](../crates/cooee-connectors/src/connectors/rpc.rs)

**`rpc`**

Forwards thread `c`'s message `msg` to its remote server (or answers it as a built-in): a `tools/call` is
checked and, for a write, asked about first (a batch is refused, so none slips past). A `tools/list` keeps
only the pick's tools, never a never. A session no call used for half an hour is let go; the client's `initialize` is kept,
so the next message greets a new session first.

One sign-in is read when the call starts and holds for all of it, also while a card waits: a call never moves on to another
sign-in, even one of the same account name. A server that needs a sign-in is sent nothing unless the account is still in
`connectors.json`, whatever token the keychain holds. The owner's Allow counts only for the server entry, account, sign-in,
tool and arguments its card was raised for (`Permit`).

Right before every request, of the first try and of a retry, a `tools/call` is checked again, the grant is read again
(`Call::granted`), and the sign-in and the token's expiry are looked at. When the persona's pick now names another
account, the server's entry changed, the account was signed out or in again, the grant ended or the token expired, nothing
more is sent and the call says so.

When the server answers 401 to an OAuth token, the token is refreshed once and the message is sent once more, with no
second card. A second 401 is the answer. Calls refused with the same token share one refresh, however short the new
token's life, while it is valid. A pasted token has nothing to refresh, so its 401 is the answer.

A session belongs to one URL, transport, set of header references, account and sign-in: when one of them changes, the next
message opens a new session. A new session is also opened when an HTTP server answers 404 to a request that carried a
session's id, when a request failed, and when an SSE server answered 401. A 404 to a request with no session id is the
answer, and the message isn't sent again. A new session is greeted first with the client's own `initialize` and
`notifications/initialized`; a message that is itself part of the greeting is sent once. The server takes `initialize` only
with a result for that request's own id. Unless it takes each step, the message isn't sent, and the next one greets again:
so too when the client sent the step itself. A session let go closes its SSE stream as soon as no call waits for an answer
on it.

A `tools/list` answer keeps the tools of the grant as it is when the answer arrives.

`now` is a `Clock`, read at each step and not once for the call: a card or another call's refresh can take minutes, and a
token must still be valid when it is sent.

## [`crates/cooee-connectors/src/mcp/grant.rs`](../crates/cooee-connectors/src/mcp/grant.rs)

**`key`**

cooee's MCP key at `path` (`mcp.key`): made once (32 random bytes, hashed), owner-only, and read back exactly as
stored (a trailing newline too) so every thread's token stays the same across upgrades. Made again only when
the file is empty or too short to be one, whose tokens could be guessed. A lock beside it (`mcp.key.lock`,
owner-only) lets only one of two cooees starting together make it.

## [`crates/cooee-connectors/src/mcp/propose.rs`](../crates/cooee-connectors/src/mcp/propose.rs)

**`entries`**

The MCP servers a thread's agent launches with: cooee's own, then each picked server through `exe`'s proxy, all
reaching cooee at `url` with the thread's token. A picked server that is off, or whose references don't
resolve, refuses the launch.

## [`crates/cooee-core/src/migrate.rs`](../crates/cooee-core/src/migrate.rs)

**`apply`**

Does it, logging each line as it goes: stages every file, commits them by renames (the routines files, then `agents/`), then the backups.

A failure while staging leaves the install as it was. A rerun after a later failure never overwrites what was committed.

## [`crates/cooee-desktop/src/features/chat/state.rs`](../crates/cooee-desktop/src/features/chat/state.rs)

- `Effect::Reload` — The cursor was too old: load the slice again (and stream from its cursor).

- `Effect::Home` — A thread row may have changed: load Home again.

- `Chat::taking` — Whose turn it is in a group. Gone when the group stops, with the asks still shown.

- `Chat::unsent` — Sent and not yet back as an item: kept as a bubble until it is (or the send failed).

## [`crates/cooee-desktop/src/features/chat/state/rows.rs`](../crates/cooee-desktop/src/features/chat/state/rows.rs)

- `Row::Speaker` — A group's bot, by id, over its run of replies. A chat with one bot has none.

**`Row::Card`**

Boxed: a card is far bigger than the other rows. `thread` is where `/approve` goes (the member's session
for a room ask, or this chat's thread otherwise).

## [`crates/cooee-desktop/src/features/chat/draft.rs`](../crates/cooee-desktop/src/features/chat/draft.rs)

- `Sent::Text` — Send this text and any attached files.

- `Sent::Command` — Run this command now (`/new`, `/stop`).

- `Sent::Model` — `/model`: `None` opens the model picker. `Some(m)` picks `m` (empty resets to agent default).

- `SubmitOutcome::Empty` — Nothing typed or attached.

- `SubmitOutcome::NoTarget` — Cannot send because no chat (or new chat) is selected. Draft and attachments stay intact.

- `SubmitOutcome::Send` — Valid action. Draft and attachments have been cleared.

## [`crates/cooee-desktop/src/features/home/state.rs`](../crates/cooee-desktop/src/features/home/state.rs)

- `Row::members` — Empty for a chat with one bot, so it also says which chats are groups.

## [`crates/cooee-desktop/src/app.rs`](../crates/cooee-desktop/src/app.rs)

- `Desk::new_chat` — The persona a new chat (`+`) starts with, while one is being written.

## [`crates/cooee-desktop/src/shared/link.rs`](../crates/cooee-desktop/src/shared/link.rs)

- `Heard::Event` — Thread `0`'s event.

- `Heard::Home` — The home stream: a row may have changed.

- `Heard::End` — A stream ended for good. Why, when it was refused.

## [`crates/cooee-ffi/src/client.rs`](../crates/cooee-ffi/src/client.rs)

**`pair`**

`POST /pair` with a typed code (non-digits are dropped). Keeps the token when it paired (a `Paired` without
a `cooee` cookie is an error, and the token held stays). The token is kept the moment the answer is read,
even if Swift cancels just after: the server already paired and the one-shot code is spent. A call cancelled
before it answers keeps nothing.

## [`crates/cooee-ffi/src/client/rooms.rs`](../crates/cooee-ffi/src/client/rooms.rs)

**`CooeeClient::create_group`**

Two to five bots. With an empty title the group carries its bots' names until the owner's first message names it. Calling
again with the same `random_id` answers the first group.

**`CooeeClient::seat_bot`** and **`CooeeClient::unseat_bot`**

The place a bot has in the group is the order it answers in. Renaming and muting a group use `move_chat` without a bot.
A group keeps at least two bots. Taking out the one that has the turn passes the turn on.

## [`crates/cooee-ffi/src/models/home.rs`](../crates/cooee-ffi/src/models/home.rs)

**`mention_parts`**

Uses the server's own rule for `@name`, so a name is bold exactly when it picks who answers. `Seated::handle` is what to
write after `@`: the bot's name without spaces, or its id when the name has marks the rule stops at.

## [`crates/cooee-ffi/src/client/search.rs`](../crates/cooee-ffi/src/client/search.rs)

**`CooeeClient::search_messages`**

The optional chat scope is applied on the server, before the five-result cap. An older server may ignore it, so the client also drops hits from any other thread.

**`CooeeClient::message_context`**

A window centred on the exact item, independent of the live transcript, subscription and read cursor. It holds ordinary messages only: old cards cannot approve requests, and a jump never advances a read mark.

## [`crates/cooee-ffi/src/error.rs`](../crates/cooee-ffi/src/error.rs)

**`FfiError::Http`**

The server answered `status`. `text` is its own message, or empty when it wasn't cooee's (the legacy
`APIError`).

- `FfiError::Network` — The request didn't get an answer (no route, refused, timed out, TLS).

- `FfiError::Decode` — The answer wasn't the type it should be.

**`FfiError::Unpaired`**

The server said this device paired but set no `cooee` cookie: its one-shot code (or claim) is spent, so only
pairing again can help.

**`FfiError::Local`**

This device couldn't make the request at all (a token that isn't a valid header value, the bridge's runtime):
the same call would fail the same way.

- `FfiError::BadUrl` — The server URL or a path didn't parse.

- `FfiError::Birds` — The GPU couldn't draw (no adapter, no device, a validation error).

## [`crates/cooee-ffi/src/models.rs`](../crates/cooee-ffi/src/models.rs)

- `PairResult::Wrong` — Wrong: `left` tries this minute.

- `PairResult::Expired` — No code is open: run `cooee pair` again.

- `PairResult::Limited` — Too many tries from this address: wait `wait` seconds.

- `ClaimResult::Waiting` — Not answered yet: ask again soon.

- `ClaimResult::Declined` — Declined by the device named `by`.

- `ClaimResult::Gone` — The request ran out: ask again.

## [`crates/cooee-ffi/src/models/body.rs`](../crates/cooee-ffi/src/models/body.rs)

- `ItemBody::You` — The owner's message: its text, its files' names, and whether it was spoken.

- `ItemBody::Agent` — The agent's reply, in markdown.

- `ItemBody::Tool` — A tool call: what it did, to what, and how it went.

- `ItemBody::Card` — A card: the persona's own, or one waiting on the owner.

- `ItemBody::Note` — Anything else, as one quiet line (a note, a link, a routine's run, an ended session).

## [`crates/cooee-ffi/src/models/card.rs`](../crates/cooee-ffi/src/models/card.rs)

- `CardView::Prose` — Markdown.

- `CardView::Choice` — 2 to 4 options, the recommended one first. `answered` is the line under it once the owner picked.

- `CardView::Table` — A comparison.

- `CardView::Chart` — A bar, line or pie chart.

- `CardView::Form` — Fields and a submit button.

- `CardView::Ask` — A card waiting on the owner.

- `AskKind::Approval` — An agent's or a persona's approval.

- `AskKind::Run` — A command to run.

- `AskKind::Secret` — A masked secret, behind Face ID.

- `AskKind::Config` — A config change.

- `AskKind::Proposal` — cooee's own proposal.

- `AskKind::Thread` — A pick of a thread.

## [`crates/cooee-ffi/src/models/events.rs`](../crates/cooee-ffi/src/models/events.rs)

- `StreamEvent::Item` — An item was added or changed.

- `StreamEvent::Text` — Streamed reply text since the last `Text`.

- `StreamEvent::State` — The turn in progress changed.

- `StreamEvent::Queue` — Every message queued behind this turn.

- `StreamEvent::RoomAsk` — A room member's ask opened or was answered.

- `StreamEvent::RoomTurn` — A room member takes its turn, or does something else in it (`doing`).

- `StreamEvent::RoomStop` — A room's turns stopped: `done`, `cap`, `stop` or `deadline`.

- `StreamEvent::Reset` — The cursor was too old: reload the slice. The stream ends after it.

- `StreamEvent::Changed` — The home stream: a thread row may have changed.

## [`crates/cooee-ffi/src/models/connectors/choice.rs`](../crates/cooee-ffi/src/models/connectors/choice.rs)

- `picked` — A bot's picks after one change. `had` holds each connector's last pick, so one turned on again gets its
  account and tools back; if that account has been signed out since and another has not, it gets that one with the same
  tools. One turned on before any account exists names `default`, the first one the apps sign in.
  The server never widens a pick that names its tools by leaving them out, so every tool is sent as the whole list
  once a limit was set.

- `bot_connectors` — The rows keep the registry's order, whether or not the bot uses them. A pick whose connector was
  removed comes last. `sign_in` names the account the row's button signs in; while it is set the row has no switch.

## [`crates/cooee-ffi/src/client/connectors.rs`](../crates/cooee-ffi/src/client/connectors.rs)

- `connector_signin` — Starts signing in one account. With `open`, the browser signs in and comes back to
  `cooee://connector?flow=<id>`; the app asks `connector_flow` until the state is no longer `waiting`. A lost
  connection does not end it. An HTTP refusal does: the server forgets a flow after ten minutes. Without `open`, the
  owner pastes a token.

- `connector_callback` — The address a service's own sign-in client must send the browser back to.

## [`crates/cooee-ffi/src/sse.rs`](../crates/cooee-ffi/src/sse.rs)

- `Parser::size` — Bytes held for the frame being read.

- `Parser::skipping` — Dropping the rest of an overlong line.

- `Parser::broken` — The frame being read lost a line: dropped at its blank line.

- `Parser::after_cr` — The last line ended on a `\r` at the chunk's end: a `\n` opening the next chunk belongs to it.

## [`crates/cooee-ffi/src/stream.rs`](../crates/cooee-ffi/src/stream.rs)

- `EventListener::on_event` — An event, in order.

- `EventListener::on_connection` — The connection changed.

**`EventListener::on_end`**

The stream ended for good: a thread's after a `reset` (`None`) or a refusal, the home stream's after a `401`,
a `404` or a `Local` error. Either one's with `Local` if it panicked.

## [`crates/cooee-http/src/router.rs`](../crates/cooee-http/src/router.rs)

**`router`**

The typed API over `served`, nested under `API`, behind the gate: requests must name `bind`, localhost or one
of the config's `allowed_hosts`. Devices are paired in the data folder. `/status` reports the last crash in
`crashes`.

## [`crates/cooee-hub/src/hub/core.rs`](../crates/cooee-hub/src/hub/core.rs)

- `HubError::NoThread` — No thread has that id (HTTP 404).

- `HubError::Refused` — cooee refused it. The text says why (HTTP 400).

- `HubError::Stale` — What it changes changed meanwhile (HTTP 409).

- `HubError::Shed` — shed refused it or is unreachable.

- `HubError::Unsure` — shed took the message but its answer was lost or failed, so the agent may have it (HTTP 502).

- `HubError::Store` — The store failed.

- `Hub::discarded` — Terminals cooee is done with that shed wouldn't close yet (see `discard`).

## [`crates/cooee-hub/src/hub/events.rs`](../crates/cooee-hub/src/hub/events.rs)

- `Resume::Replay` — The events after the cursor, oldest first, then the live ones follow.

- `Resume::Reset` — The cursor is too old: send `StreamEvent::Reset` and end the stream.

## [`crates/cooee-hub/src/hub/memory.rs`](../crates/cooee-hub/src/hub/memory.rs)

**`remember`**

An agent's `remember` in thread `id` (#126, #216): an edit of its persona's notes, for its next sessions. The answer names the note's id and the characters used. In a routine's run (#219) it only raises a card, and the edit is made when the owner approves it.

**`news`**

What persona `persona`'s threads said after line `mark` (#219), routine runs left out: none when the owner said nothing since. For its `heartbeat` (#498) routines' results count and only its own runs are left out: none when nothing was said since.

**`history`**

An agent's `history` in thread `id` (#217): a search of its persona's threads (`query`, at most `limit` hits), or a page of one of them (`thread`, before item `before`). In Chief's own chat (#664) `whose` names another persona to search, and any thread may be read.

**`find_in`**

The owner's search of message text in one open thread, or across Home's chats with none. The scope is applied before the cross-thread limit, and archived threads are left out.

## [`crates/cooee-hub/src/hub/secret.rs`](../crates/cooee-hub/src/hub/secret.rs)

**`secret`**

An agent's `secret` in thread `id`: a saved one (its persona's, else a shared one) is typed into the terminal at once once the persona used it, its first use asks the owner (#1043). Else a card asks the owner, whose value (with Face ID) is typed once and kept only when the agent asked to save it.

## [`crates/cooee-proto/src/agents/agent.rs`](../crates/cooee-proto/src/agents/agent.rs)

**`cards`**

The kit of cards its replies may use (#776), one of `super::show::NAMES` or `none` (text only). Unset: `show` (#854).
Legacy `agent.toml`s name it `blocks`: the alias only reads them (see `.drover/rules.md`, rule 2). Saves write `cards`.

**`unknown`, `warning`**

The keys of the bot's `agent.toml` that this version doesn't know, at any depth (`fuse`, `mail.fuse`, `mcp[0].tool`).
The bot is listed and runs without them, its panel shows `warning`, and a save leaves them in the file. A connector
pick with such a key (or `mcp[0][3]`, a value too many) gets no tools: a misspelt or newer limit must not read as "every
tool".

An older app edits a bot by sending back the `Agent` it read, without the fields it doesn't know. So a new setting must
be kept by a save that leaves it out (`kept`).

`PUT /personas/{id}/connectors` is the exception: it sets what a bot may do, so a pick with a key the server doesn't
know is refused with 400 and nothing is saved.

## [`crates/cooee-proto/src/chat/item.rs`](../crates/cooee-proto/src/chat/item.rs)

**`Unknown`**

A message of a kind this version doesn't know, or a known kind it can't read, such as a `card` of a newer kind. The apps
show `Unknown::LINE` in its place. It keeps every field, so a server that was rolled back stores it unchanged. A message
with no `kind` is still an error.

An approval is one too when the `card` sent with it can't be read, or asks something else than the card this version
would draw: another kind, title, options, command, detail, path or folder, or answered when this one waits. So its
buttons never stand under the wrong words. What each version words or decides for itself may differ (`status`, `failed`,
`row`, `persona`, `face_id`, and `~` for a home folder), and a new field in the card is ignored. An approval with no
`card`, as older versions stored it, is read as before.

The folder is the one the command runs in: `runs_in`, else the bot's `folder`.

It waits on the owner while its server's `waits` says so, also in its group after a restart (`Item::open`). When it is
older than the page, the page carries it as `waiting`, unless a config card that can be answered waits too. When the
agent's turn ends, its own question closes like any other: `waits` turns false and `line` says why. One with a `form` is
cooee's own and stays open.

## [`crates/cooee-proto/src/unknown.rs`](../crates/cooee-proto/src/unknown.rs)

**`unknown_keys`**

API types ignore fields they don't know, so an app reads what a newer server sends. What a person or an agent writes by
hand is checked with this instead: `agent.toml`, an old profile and the arguments of Chief's `persona` and `access`. So
are the connector picks an app saves. A value past the end of a struct written as a list is found by its place
(`mcp[0][3]`). When it can't look at the whole value it is an error, never a shorter list. It doesn't see inside a
tagged enum, so the `show` tool compares a card with every key a card of its kind has: a key left blank passes only
where the card has it.

## [`crates/cooee-proto/src/api/alive.rs`](../crates/cooee-proto/src/api/alive.rs)

- `Haptic::Light` — A send, a reaction.

- `Haptic::Success` — An answered card.

- `Haptic::Heavy` — A setup chat's persona hatched: its first reply.

- `Haptic::Warning` — A failed turn.

## [`crates/cooee-proto/src/api/devices.rs`](../crates/cooee-proto/src/api/devices.rs)

- `PairRequest::Waiting` — Waiting for approval: the check word, and when it runs out (Unix ms).

- `PairRequest::Waiting::word` — The check word.

- `PairRequest::Waiting::until` — When it runs out (Unix ms).

- `PairRequest::Approved` — Approved by the named device: collect it with `POST /pair/claim`.

- `PairRequest::Approved::by` — Who said yes.

- `PairRequest::Declined` — Declined by the named device.

- `PairRequest::Declined::by` — Who said no.

- `PairRequest::Gone` — Ran out, cancelled or never made.

## [`crates/cooee-proto/src/api/pairing.rs`](../crates/cooee-proto/src/api/pairing.rs)

- `PairOutcome::Paired` — Paired: the cookie is set.

- `PairOutcome::Wrong` — Wrong code: `left` tries this minute.

- `PairOutcome::Wrong::left` — Tries left this minute.

- `PairOutcome::Expired` — No code is open: run `cooee pair` again.

- `PairOutcome::Limited` — Too many tries from this address: wait `wait` seconds.

- `PairOutcome::Limited::wait` — Seconds to wait.

- `ClaimState::Paired` — Approved: the cookie is set.

- `ClaimState::Waiting` — Not answered yet: ask again soon.

- `ClaimState::Declined` — Declined by the named device.

- `ClaimState::Declined::by` — Who said no.

- `ClaimState::Gone` — The request ran out: ask again.

## [`crates/cooee-proto/src/api/status.rs`](../crates/cooee-proto/src/api/status.rs)

**`Status`**

`GET /status` and `GET /api/v1/status`: the heartbeat, open to any client of this cooee's names.

Includes generic service heartbeat fields (`service`, `version`, `started_at`, `status`, `message`,
`crashed`) alongside Cooee's own client fields (`ok`, `started`, `now`, `paired`).

## [`crates/cooee-proto/src/api/stream.rs`](../crates/cooee-proto/src/api/stream.rs)

**`StreamEvent`**

One event a stream sends: its SSE event name (`StreamEvent::name`) is the variant's kebab-case tag, its data
line is the payload (`StreamEvent::data`).

The thread stream sends `item`, `text`, `state`, `queue`, `room-ask`, `room-turn` and `room-stop`, or one
`reset` and ends when its cursor is too old to replay from. The home stream sends `changed` whenever a thread
row may have changed. A `state` always carries the whole `Turn` (legacy hub tests also sent `state` with `{}`
as a bare marker: that is a `Turn::default()` here, the one shape a client ever decodes). A room's own state is
`blocked` while a member's ask is open, `working` while someone has a turn, then `done`.

- `StreamEvent::Item` — An item was added or changed: the whole item, as the slice holds it.

- `StreamEvent::Text` — Streamed text of the reply in progress.

- `StreamEvent::State` — The turn in progress changed.

- `StreamEvent::Queue` — The messages queued for the turns after this one, all of them.

- `StreamEvent::RoomAsk` — A room member's ask opened or was answered (#178).

- `StreamEvent::RoomTurn` — A room member takes its turn (#155), or does something else in it: `doing` is a short phrase.
  The slice's `taking` is the same, for a client that opens the room meanwhile.

- `StreamEvent::RoomStop` — A room's turns on the owner's message stopped (`done`, `cap`, `stop` or `deadline`).

- `StreamEvent::Reset` — The cursor is too old to replay from: reload the slice. Its data is `{}`.

- `StreamEvent::Changed` — The home stream: a thread row may have changed. Its data is `{}`.

## [`crates/cooee-proto/src/chat/cards.rs`](../crates/cooee-proto/src/chat/cards.rs)

- `ChatCard::Prose` — Markdown: what a refused card falls back to.

- `ChatCard::Choice` — A choice of 2 to 4 options the owner taps, the recommended one first.

- `ChatCard::Table` — A comparison.

- `ChatCard::Chart` — A bar, line or pie chart.

- `ChatCard::Form` — Fields and a submit button (the `ask` kit only).

- `ChatCard::Approval` — An agent's approval: its options, for a persona's own action, what it does, where, and what it touches.

- `ChatCard::Approval::action` — The kind of action.

- `ChatCard::Approval::persona` — A persona harness request's words. None: the agent's own approval.

- `ChatCard::Approval::subject` — What it acts on: the path, command, URL or `server/tool`.

- `ChatCard::Approval::folder` — Where it runs: the persona's space, `~` for home.

- `ChatCard::Approval::why` — The agent's own reason.

- `ChatCard::Approval::paths` — The paths it names.

- `ChatCard::Approval::outside` — It names a path outside its space.

- `ChatCard::Approval::detail` — A change's detail, when it carries one.

- `ChatCard::Run` — A run card: what for, the command, its folder and what it touches. Approve / Deny with Face ID.

- `ChatCard::Run::command` — The command.

- `ChatCard::Run::folder` — The folder it runs in.

- `ChatCard::Run::why` — What it is for.

- `ChatCard::Run::paths` — The paths it touches.

- `ChatCard::Secret` — A masked secret the owner types, behind Face ID. It goes to its tool only, never to the agent.

- `ChatCard::Secret::name` — The secret's name.

- `ChatCard::Config` — A config change: its diff, to apply or discard.

- `ChatCard::Config::diff` — The exact change.

- `ChatCard::Proposal` — cooee's own proposal (an MCP server, a routine): its detail, Approve with Face ID.

- `ChatCard::Proposal::detail` — What it adds.

- `ChatCard::Thread` — A pick of a thread.

- `ChatCard::Thread::detail` — What it picks for.

- `Input::Text` — Text, at most 2000 characters.

- `Input::Toggle` — On or off.

- `Input::Picker` — One of `options`.

- `Answer::Choice` — An option of a choice, by value.

- `Answer::Other` — A choice's free-text answer.

- `Answer::Form` — A form's values, by field name.

## [`crates/cooee-proto/src/logins.rs`](../crates/cooee-proto/src/logins.rs)

- `SignInStep::None` — No sign-in is open.

- `SignInStep::Starting` — The provider's page isn't known yet.

- `SignInStep::EnterCode` — The owner types `code` into the page.

- `SignInStep::PasteCode` — The owner pastes the code the page shows. `why` is set when the last one was refused.

- `SignInStep::PasteAddress` — The owner pastes the address the browser couldn't open. `why` is set when the last one was refused.

- `SignInStep::Checking` — The provider checks what the owner did.

- `SignInStep::Unclear` — The provider's screen has no page or code cooee knows.

- `SignInStep::Done` — Signed in.

- `SignInStep::Failed` — It ended without a sign-in. `why` says how.

## [`crates/cooee-proto/src/rules/reach.rs`](../crates/cooee-proto/src/rules/reach.rs)

**`reached`**

The commands `line` could run, for a deny or ask rule to catch. The line is read several ways: with its quotes,
`$(..)`, backticks and brackets as edges between commands, with its quotes and backslashes dropped, and with its words
unquoted as the shell does it, where quoted text and brackets stay inside their word. Unquoting decodes `$'..'`
(`$'\x72m'` is `rm`) and reads `$".."` as `".."`. It is applied again to its own result, up to three deep, so the
script in `sh -c '..'` is unquoted as well.

Each reading gives a command once, from its first word: `env cargo publish` comes back whole, not also as
`cargo publish`. Match the results with `Rule::reaches`, which looks from every word on. `Rule::matches` looks from the
first word only, so it misses a wrapped command.

The readings err toward a match: `echo 'cargo publish'` reaches `cargo publish` too. They can still miss a command:
variables, globs and brace lists are not expanded, and `$'..'` is not decoded in a script nested deeper than that.

## [`crates/cooee-proto/src/rules/rule.rs`](../crates/cooee-proto/src/rules/rule.rs)

**`Rule::reaches`**

Whether a run rule is about the command `line`, one of those `reached` returns, read from any of its words on. So
`cargo publish *` reaches `cargo publish`, `env cargo publish`, `sudo cargo publish --dry-run` and
`VAR=1 cargo publish`, and also `echo cargo publish`. It is for deny and ask rules. An allow rule uses
`Rule::matches` on each of `commands`, so it never allows a wrapper for the command it wraps.

## [`crates/cooee-routines/src/ops/alert.rs`](../crates/cooee-routines/src/ops/alert.rs)

- `AlertError::BadSignature` — Missing or invalid `X-Signature-256: sha256=<hex>` header.

- `AlertError::InvalidBody` — Malformed JSON or unsupported alert payload.

- `AlertPayload::Alive` — Dead-man's switch heartbeat (`kind: "alive"`).

- `AlertPayload::Event` — A single structured event (`signal`, `check`, `host`, `reminder`, `job`, or `alert`).

- `AlertPayload::Batch` — A grouped batch (`kind: "batch"`).

- `AlertPayload::Generic` — A generic alert JSON payload without a `kind` discriminator.

## [`crates/cooee-routines/src/routines/heartbeat.rs`](../crates/cooee-routines/src/routines/heartbeat.rs)

**`ended`**

Heartbeat thread `meta`'s turn `turn` ended in `chat` (config folder `config`, data folder `data`): its run's
watermark says why it stayed silent, or that it pushed. The push it sends when so (the caller checks the persona's
notify level before sending it).

## [`crates/cooee-routines/src/routines/runtime.rs`](../crates/cooee-routines/src/routines/runtime.rs)

- `Host::token_of` — Thread `thread`, when `token` is its agent's MCP token.

- `Host::inbox` — Persona `persona`'s inbox, if it has one.

- `Host::say` — Adds `body` to thread `thread`.

- `Host::propose_later` — A card in `thread` saying what (tool) and its detail. Approving it with Face ID runs `then`.

- `Host::ask_keep` — A keep-running card in `thread` asking `what`, with `keep` and `stop`.

- `Host::thread` — Thread `id`.

- `Host::unseen` — Whether thread `id` has items the owner hasn't seen.

- `Host::went` — How the run keyed `key` in thread `thread` went: running, done, or failed and why. A run is stored as running when it starts, and each tick settles it.

**`Host::news`**

What persona `persona`'s threads said after line `mark` (with `owner_only`, only when the owner spoke), and the newest line's time: see `crate::history::since`.

- `Host::queue_as` — Queues `text` keyed `key` in thread `thread` as routine `routine`'s message.

- `Host::start` — Starts a new thread as `who` with `launch`'s first message: its id.

- `Host::cheapest` — The model and effort a background run of `agent` picks when it names none (#219): its provider's cheapest.

- `Host::alert` — Sends a passive push to the owner's devices.

- `Host::get` — `GET url` with `headers`: the status and the body.

**`every`**

Runs `Runner::tick` every `beat`, from now on, with `[hooks]`, `Runner::catch_up` every 15 minutes (the server serves the hooks' listener).
Each stops once the runner is dropped: it holds the runner (and so its host) only while it runs a step, so a
server stopped in-process frees its hub and files.

## [`crates/cooee-routines/src/routines/runtime/book.rs`](../crates/cooee-routines/src/routines/runtime/book.rs)

**`create`**

`create_routine` by thread `id`'s agent (`token`: its MCP token): a schedule is stored, then its chat gets the `Created routine` line. A GitHub, webhook or script one only raises a card, and is stored when the owner approves it with Face ID.

## [`crates/cooee-routines/src/routines/runtime/sheet.rs`](../crates/cooee-routines/src/routines/runtime/sheet.rs)

**`add` and `save`**

The owner's own routine, from the sheet in either app. A wrong value is refused as `BAD_<FIELD>: <a sentence>`, which `RoutineFault::read` turns back into its field. Saving changes when it runs only if that was edited, so a rename keeps a webhook's key and a cron the sheet can't show.

**`key`**

A webhook routine made in the sheet gets a key of its own, the secret `ROUTINE_<number>`, dropped with the routine or its webhook. `GET /routines/{id}/key` shows only such a key. A secret the owner named needs Face ID, in `POST /secrets/view`.

## [`crates/cooee-server/src/stop.rs`](../crates/cooee-server/src/stop.rs)

**`serve_until`**

`serve` inside this process until `stop` is stopped, for embedding and the in-process test harness: without
its process-wide parts (no panic hook, perf log, or Ctrl+C/`SIGTERM` handling). `/status` reads the last crash
from `crashes`.

## [`crates/cooee-store/src/history.rs`](../crates/cooee-store/src/history.rs)

**`since`**

What `threads` said after line `mark` (ms), a routine's prompts left out: none when nothing was said since, or with `owner`, when the owner said nothing since, else the newest lines that fit in `NEW` characters, oldest first, `<thread> <date> <who>: <text>` each, and the newest line's time, the next mark.

**`hits`**

None for a blank `query`. Else the newest message across `threads` holding every word of `query` (case-insensitive) per thread, newest first, at most `limit` and `HITS`. Its snippet at most `SNIPPET` characters, starting `lead` characters before the first word.

## [`crates/cooee-voice/src/lib.rs`](../crates/cooee-voice/src/lib.rs)

- `Event::Mic` — The mic button: start dictating, or stop and send what it heard.

- `Event::Heard` — Dictation heard more.

- `Event::Level` — The voice level.

- `Event::Start` — Call (or bring the call screen back) at Unix milliseconds `now`.

- `Event::Said` — The call heard one utterance.

- `Event::Spoken` — The reply finished speaking.

- `Event::Mute` — Mute or unmute.

- `Event::Speaker` — Loudspeaker on or off.

- `Event::Shown` — The call screen shown or hidden.

- `Event::End` — Hang up.

- `Event::Item` — The thread's stream sent an item.

- `Effect::Dictate` — Start (or restart) dictating.

- `Effect::StopDictating` — Stop dictating.

- `Effect::Hear` — Start (or restart) hearing the call's utterances.

- `Effect::StopHearing` — Stop hearing.

- `Effect::Meter` — Start (or restart) metering the voice level.

- `Effect::StopMeter` — Stop metering.

- `Effect::Send` — Send `text` as the chat's message.

- `Effect::Say` — Send `text` to `thread` as a voice turn, queued when a turn is working.

- `Effect::Speak` — Speak `text`. It sends `Event::Spoken` when done.

- `Effect::StopSpeaking` — Stop speaking.

- `Effect::Hush` — Silence the voice.

- `Effect::Speaker` — Loudspeaker on or off.

## [`crates/cooee/tests/support/server.rs`](../crates/cooee/tests/support/server.rs)

- `Server::InProcess` — `cooee_server` on a thread of this process, until its `Stop`. Its `Slot` goes back once it stops.

- `Server::Child` — A `cooee serve` process (group), until `SIGTERM`.
