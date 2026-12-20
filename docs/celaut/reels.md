# Reels interface (gRPC with protobuf)

Proposal (2026-12-20). Language: ASD-STE100 (Simplified Technical English).

This document is the specification of the "reels" interface. A service that follows it can
show a **feed** of short-form content on the full screen of Celaut. The user moves from one
**reel** to the next with a vertical swipe. A reel has one or more **pages**: a video, an
image or a text. The user moves between the pages of a reel with a horizontal swipe. Each reel
has a button to like it and a button to dislike it at the bottom. A counter at the top tells
the user how many reels they have seen, how long they have been in the feed, and how much
attention they give to each reel. The client makes this counter itself. The only data that goes to the service is the vote.

The messages and the calls are defined in [reels.proto](reels.proto). It imports
[chat.proto](chat.proto) for `Hash`, `FileReference`, `ImageContent` and `FileService`. This
document gives the rules that the `.proto` files cannot give. If this document and the
comments of `reels.proto` do not agree, this document is right.

`reels` is the sister of [cards.md](cards.md). It has the same slot rules, the same transport,
the same versioned events and the same queue with no connection. The difference is the
purpose: a deck of `cards` collects a decision on each card and the card is then done. A feed
of `reels` shows content that the user can see again, and the vote does not remove the reel.
A feed can also have no end: a service can connect Celaut to a network such as TikTok or
Instagram, and Celaut then becomes a client that works for the user (section 7, "Session
counter").

Client: `ReelsClient` in `app/lib/celaut/reels_client.dart` and `ReelsScreen` in
`app/lib/ui/celaut/reels_screen.dart`. The session counter is `ReelsSession` in
`app/lib/celaut/reels_session.dart`.

## 1. How to read this document

The requirement words (**must**, **must not**, **can**) and the terms **service**,
**client**, **instance**, **file**, **hash** and **absent** have the meaning of `chat.md`,
section 1. More terms:

| Term | Meaning |
|---|---|
| feed | One `Feed` of `reels.proto`: a `feed_id` and an ordered list of reels |
| reel | One `Reel`: a `reel_id`, 1 to 10 pages, the vote of the user and optional title, author and tone |
| page | One `ReelPage` of a reel: a video, an image or a text, with an optional caption |
| vote | A `Vote`: `VOTE_NONE`, `VOTE_LIKE` or `VOTE_DISLIKE`. A user has one vote for each reel |
| current reel | The reel that is on the screen. The user changes it with a vertical swipe |
| current page | The page of the current reel that is on the screen. The user changes it with a horizontal swipe |
| version | `FeedEvent.version`: the number of the state of the service after the event |
| session | The time in which the user uses the feed. The client counts the reels that the user sees and the time in it (section 7) |

## 2. Decisions

| Topic | Date | Decision |
|---|---|---|
| A separate interface | 2026-12-20 | Proposal. A feed is not a deck of `cards.md`. A card is done after a decision and the deck ends. A reel is content that the user can see again, and the feed has no end that the user must reach. The two have different rules for the media, the vote and the order, so the interface has its own tag and its own slot |
| Transport | 2026-12-20 | Proposal. As `cards.md`, section 2: gRPC over h2c on its own slot, with events that have a version and votes that have an `idempotency_key` |
| Movement | 2026-12-20 | Proposal. A vertical swipe goes to the next or the previous reel. A horizontal swipe goes to the next or the previous page of the reel. A move is a local act of the client and does not go to the service. A reel that the user has seen is not marked: the service does not know it |
| Pages | 2026-12-20 | Proposal. A reel has up to 10 pages, each one a video, an image or a text. A reel can mix the three. This is the form of a carousel |
| Counter | 2026-12-20 | Proposal. The counter at the top is for the user and not for the service: it shows how many reels the user has seen, how long the user has been in the feed, and an attention percentage. It is the answer of Celaut to the endless scroll. It informs and it does not limit: the client does not stop the feed, does not lock it and does not ask the user to wait. The client makes the counter, the service does not send it and never gets it. The feed has no counters of likes: the interface does not give the service a way to show the number of votes of other users |
| Attention | 2026-12-20 | Proposal. The counter has a percentage of attention. It is in proportion to the time that the user stays on each reel: less time on each reel is less attention. It is a number for the user to see a habit (many fast swipes), and not a judgment: it has no color, no warning and no goal. The client makes it with a fixed rule (section 7) and the service does not get it |
| Endless feed | 2026-12-20 | Proposal. A service can make a feed with no end (`has_more`) and keep the size of the feed with `reels_removed` and `reels_added`. A service that connects Celaut to another network can use it. The tools that keep the user informed are in the client, and the service cannot turn them off |
| Vote | 2026-12-20 | Proposal. A vote is the state that the user wants (`VOTE_LIKE`, `VOTE_DISLIKE` or `VOTE_NONE`), not a change. A new vote replaces the old one. A tap on the button that is on takes the vote away. So the service cannot count a vote twice, also if a message comes twice |
| Files | 2026-12-20 | Proposal. A video or an image is a `FileReference` or an `ImageContent` of `chat.proto`. The client reads it with `FileService.DownloadFile` on the same slot, only when it needs it. The client checks the hash before it uses the bytes. A video is played from a complete file, not from a stream |
| Sound | 2026-12-20 | Proposal. A video starts with no sound. The user turns the sound on with a button on the video |
| Look | 2026-12-20 | Proposal. As `cards.md`: the service chooses only from the fixed set `ReelTone`. The client takes the colors from its theme. No script, no markup, no network resource |
| Pointer from the chat | 2026-12-20 | Proposal. A chat message can point to the slot with `slot_link` (`chat.md`, section 5.8). The user opens the feed with a tap |

## 3. Declaration in the service interface

A service follows this interface if its `Service.Api` has one `Slot` with these values
(`nodo:protos/celaut.proto`, `Service.Api.Slot`):

| Field | Value |
|---|---|
| `transport.tags` | contains `tcp` |
| `protocol_stack` | from bottom to top: a `Protocol` with the tag `http2`, above it a `Protocol` with the tag `grpc`, and above it a `Protocol` with the tag `reels` |

The rules of `cards.md`, section 3, apply, with `reels` in place of `cards`:

- A slot counts only if the instance has that port in `Instance.uri_slot`.
- If no slot counts, the client must not show a feed for the instance.
- The service must listen on the port of the slot, and must not use that port for other
  protocols.
- A service can have a `chat` slot, a `cards` slot and a `reels` slot in the same instance, on
  different ports.
- The `prose` of the `reels` protocol can describe the feed for the user. The client does not
  parse it.

## 4. Transport

The rules of `cards.md`, section 4, apply: gRPC over HTTP/2 in clear text with prior knowledge
(h2c), no TLS, one TCP connection for all calls, at least 8 HTTP/2 streams at the same time,
unknown fields and metadata ignored, `UNIMPLEMENTED` for a call that this document does not
define.

- `reels.proto` has no package. The paths are `/ReelsService/Watch`,
  `/ReelsService/SendVote` and `/FileService/DownloadFile`.
- A service that sends videos or images must implement `FileService.DownloadFile` of
  `chat.proto` on the reels slot, with the rules of `chat.md`, section 6.4. It need not
  implement `QueryFiles` or `UploadFile`.
- The service must not send a `FeedEvent` of more than 1 MiB. A feed that does not fit is sent
  as a `feed` event with the first reels, then `reels_added` events.
- The client sets no deadline for `Watch`, and a deadline of 30 seconds for `SendVote` and of
  300 seconds for `DownloadFile` (a video is larger than an image).

## 5. Feed, reels and pages

### 5.1 Feed

| Field | Type | Rule |
|---|---|---|
| `feed_id` | string | 1 to 64 characters from `A-Z`, `a-z`, `0-9`, `-` and `_`. An empty `feed_id` means that the service has no feed to show now |
| `title` | string, optional | One line, 256 bytes or less. The client shows it in the top bar |
| `reels` | `Reel`, repeated | 0 to 200 reels, in the order that the user sees them. Each `reel_id` is unique in the feed |
| `end_text` | string, optional | A text for the end of the feed, 1 024 bytes or less |
| `has_more` | bool | `true`: the service will add more reels. The feed has no end for now. At the last reel, the client shows that it loads, and not `end_text`. A service with `has_more` must keep the feed to 200 reels or less: it removes old reels with `reels_removed` |

### 5.2 Reel

| Field | Type | Rule |
|---|---|---|
| `reel_id` | string | 1 to 64 characters from `A-Z`, `a-z`, `0-9`, `-` and `_`. Unique in the feed. It must not change when the service sends the feed again |
| `pages` | `ReelPage`, repeated | 1 to 10 pages, in order. A reel with no valid page is not shown |
| `title` | string, optional | One line, 256 bytes or less |
| `author` | string, optional | One line, 64 bytes or less. The name of the person or of the source |
| `my_vote` | `Vote` | The vote of this user that the service has now |
| `tone` | `ReelTone` | The role of the color of the reel: its frame and the background of its text pages |

### 5.3 Page

A page has one of three contents, and an optional `caption`.

| Content | Type | Rule |
|---|---|---|
| `video` | `VideoContent` | A video. See below |
| `image` | `ImageContent` | A file of `image/jpeg` or `image/png`, 4 MiB or less, with a SHA3-256 hash (`chat.md`, sections 5.1 and 6.4). `alt_text` is the text for a screen reader |
| `text` | `ReelText` | Plain text, 1 to 2 048 bytes, on the background of the `tone` of the reel. The client makes the text fit the screen and scroll if it is longer |
| `caption` | string, optional | Plain text, 512 bytes or less. The client shows it on the bottom of the page, over a background that keeps the contrast |

A `VideoContent` has:

| Field | Rule |
|---|---|
| `file` | A `FileReference` with a SHA3-256 hash, a `mime_type` of `video/mp4` or `video/webm`, and 32 MiB or less. A client that cannot decode the type shows the poster and a text that tells it, and the reel stays usable |
| `poster` | An `ImageContent` (4 MiB or less). The client shows it while the video loads and when it does not play the video by itself |
| `duration_ms` | The time of the video in milliseconds. A video of 90 seconds or less is the recommended size of a reel. The client does not need the field |
| `alt_text` | The text for a screen reader |

A page with no content, with a content that breaks a rule, or with a file that has no SHA3-256
hash is dropped by the client. The other pages stay.

### 5.4 Look

The service cannot draw. It chooses a `ReelTone` for the reel, and the client maps the value
to its theme (light or dark).

| Set | Values |
|---|---|
| `ReelTone` | `NEUTRAL`, `POSITIVE`, `NEGATIVE`, `WARNING`, `ACCENT` |

- A value that the client does not know is `REEL_TONE_NEUTRAL`.
- The client must not run a script, must not read a network resource, and must not parse
  markup in a text of a feed. Each text is plain text.
- The client must keep the contrast and the size of the text and of the buttons in each theme.
  A text on a video or an image has a background (a gradient or a shade) that keeps the
  contrast.

## 6. Calls

### 6.1 Watch

`Watch` gives the state of the feed and its changes. The rules are those of `cards.md`,
section 6.1, with `Feed` in place of `Deck`, `feed_id` in place of `deck_id`, `FeedEvent` in
place of `DeckEvent`, and `reel_id` in place of `item_id`.

1. The client calls `Watch` with an empty `ReelsWatchRequest`.
2. The service must send first a `FeedEvent` with `feed`: the whole state now, with its
   `version`. With no feed, the `feed` has an empty `feed_id`.
3. Then the service sends one event for each change, in order, while the stream is open.
4. The service must not end the stream to signal a change. It can end the stream with
   `UNAVAILABLE` when it stops.

`version` grows with each change and never goes down during the life of the instance. The
client ignores an event with a `version` that is not more than its own, and an event for
another `feed_id`.

| Event | Effect |
|---|---|
| `feed` | Replace the state. A new `feed_id` ends the old feed: the client drops its position and its local votes for the old feed. The same `feed_id`: the reels are replaced and the client keeps the position of the current reel by its `reel_id` |
| `reels_added` | Put the reels before `before_reel_id`, or at the end if it is absent or not in the feed. A reel with a `reel_id` that is in the feed is ignored |
| `reels_removed` | Remove the reels. A `reel_id` that is not in the feed is ignored |
| `reel_moved` | Move the reel before `before_reel_id`, or to the end |
| `reel_changed` | Replace the reel with the same `reel_id`. If it is not in the feed, the client ignores the event |

- The client must not move the user because of an event: a change of a reel, or a change of
  the reels around the current reel, does not change the current reel or the current page.
  This is true also when the service removes old reels of an endless feed: the current reel
  stays while it is in the feed.
- The reels that the client has counted (section 7, "Session counter") are not the reels of
  the feed now. A `reels_removed` or a `feed` event does not change the counter.
- If the current reel is removed, the current reel is the next reel (the one that was after
  it), or the last reel if there is none.
- If `reel_changed` has fewer pages than the current page number, the current page is the last
  page.
- A reel or a feed that breaks a rule of section 5 is ignored by the client; the other reels
  stay. A `feed` with a bad `feed_id` is shown as no feed.

**Lost stream.** When `Watch` ends, the client calls it again with the waits of `chat.md`,
section 6.5 (2, 3, 5, 8, then 10 seconds), while the feed is on screen. The first event of the
new stream replaces the state.

### 6.2 SendVote

`SendVote` sends the vote that the user has now for one reel. The service must reply at once,
with no wait for a model or for other work. The reply is empty: a vote gets no answer, and
makes no message in the chat.

| Field | Rule |
|---|---|
| `feed_id`, `reel_id` | The feed and the reel |
| `vote` | The vote that the user has now: `VOTE_LIKE`, `VOTE_DISLIKE` or `VOTE_NONE` (no vote). It is the wanted state and not a change |
| `idempotency_key` | 1 to 64 characters from `A-Z`, `a-z`, `0-9`, `-` and `_`, unique for each vote of the client |
| `voted_at` | The time of the tap of the user, in milliseconds since 1970-01-01 UTC |

Rules for the service:

- **Late vote.** A vote for a `feed_id` or a `reel_id` that the service no longer has is not an
  error. The service must reply `OK` and ignore it.
- **Same key.** A vote with an `idempotency_key` that the service has already taken gets `OK`
  and changes nothing.
- **State, not change.** The vote replaces the old vote of the user for the reel. The service
  keeps one vote for each user for each reel. A vote equal to the old vote changes nothing.
- **Order.** The service takes the votes in the order that they come. The client sends them one
  at a time, in order.
- The service can send `reel_changed` with the new `my_vote` after a vote. It need not do it.
- A field that breaks the rules of the table (an empty or bad `idempotency_key`, an empty
  `feed_id` or `reel_id`, or a `vote` that is not in the table) is `INVALID_ARGUMENT` with the
  reason `bad_request` in the trailer `reels-reason`.

### 6.3 Files

A page has the hash of its file, not its bytes. The client reads a file with `DownloadFile` on
the same slot, only when it needs it:

- the page that is on the screen, and its poster;
- the next page of the current reel and the previous page, if there is one;
- the first page of the next reel, and its poster.

The client must not read any other file. It checks the SHA3-256 hash of the bytes, and uses
the bytes only if the hash is right.

- The client keeps images and posters in memory only (24 MiB or less).
- The client keeps a video in a private temporary file of the app (96 MiB or less in all,
  that is at most 3 videos of the largest size). It deletes each file when the video is no
  longer in the set above, when the feed closes, and when the app starts. A file in this
  directory is never shared and never read by another app.
- A file that the client cannot read, or that fails the check, is not shown. The page shows
  its poster, or an icon that tells the user that the file is not available, and the reel stays
  usable. The user can tap the page to try again.

## 7. Client rules

- **Screen.** The feed fills the screen. The current page fills the middle. In the top bar,
  from left to right: the button to close the feed, the title of the feed, and the session
  counter. At the bottom: the button to dislike and the button to like (see below), and over
  them the title, the author and the caption.
- **Session counter.** The counter at the top has three values: the number of reels that the user
  has seen in this session, the time of the session, and the attention. For example "23 reels · 14:05". The
  client must always show it while the feed is on the screen. The service cannot hide it, turn
  it off or change it: the interface has no field for it. It has a third value, the attention
  percentage, for example "23 reels · 14:05 · 62%".
  - *Reels seen.* A reel counts when it is the current reel for 1 second or more. A reel counts
    one time for each session, also if the user goes back to it. A reel that the user passes
    quickly does not count.
  - *Time.* The time in which the feed is on the screen and the app is in front. It stops when
    the app goes to the background or the screen goes off, and when the feed is closed. A
    paused video does not stop it.
  - *Attention.* A percentage from 0 % to 100 %, in proportion to the time that the user stays
    on each reel. The rule is the same for all clients:
    1. A reel is *visited* when it becomes the current reel, also if the user leaves it at
       once. This is different from a reel that counts as seen (1 second or more).
    2. The *stay* of a reel is the time in which it is the current reel, with the feed on the
       screen and the app in front (the time of the counter, for this reel). The stays of the
       same reel in the same session are added.
    3. The attention of a reel is its stay divided by the reference of 10 seconds, with a
       maximum of 1. A stay of 10 seconds or more is 100 %. A stay of 2 seconds is 20 %. A
       stay of 0.2 seconds is 2 %.
    4. The attention of the counter is the mean of the attention of the last 10 reels that the
       user has left. With fewer than 10 left reels, it is the mean of all of them, rounded
       to a whole number. A reel that is current now is not in the mean until the user leaves
       it, so the number does not fall at each new reel.
    5. With no left reel, the client shows `–` in place of the number.

    The type of the reel and the duration of its video do not change the rule. The time that
    the user passes on the pages of a reel, with a horizontal swipe, is part of the stay. The
    client must show the number with the same style as the other two values: no color for
    "good" or "bad", no icon of warning, no text that judges. The text for a screen reader is
    "attention 62 percent". The percentage does not stop or change the feed, as the other
    values of the counter. A client can use it in the reminder of the user (a limit of the
    user for the attention is a choice of the user, as for the other values).
  - *Session.* A session starts when the user opens the feed. If the user closes the feed and
    opens a feed of the same instance in less than 10 minutes, the session goes on, with its
    reels, its time and its stays. After 10 minutes with no feed on the screen, a new session starts. The
    client keeps the session in memory while the app runs. A new `feed_id` or a refresh does
    not start a new session.
  - *Format.* The time is `m:ss`, and `h:mm:ss` from one hour. The text for a screen reader is
    in full words, for example "23 reels, 14 minutes". The client does not tell the screen
    reader about each change: it tells it only when the user asks, and at the limits of the
    user (see the next point).
  - *It informs and does not limit.* The client must not stop the feed, lock it, make it
    slower, make the user wait, or ask a confirmation to go on, because of the counter. The
    counter is the only thing that the client must do. The user can choose more (see the next
    point).
  - *Reminder (optional).* A client can offer a setting, off by default, in which the user
    chooses a number of reels or a time. When the session reaches it, the client shows one
    short notice on the feed with the counter, which the user can dismiss with a tap, and which
    does not stop the feed. The client shows it once for each limit and session. The choice and
    the notice are only of the user.
  - *Private.* The counter is local. The client does not send the number of reels, the time or
    the limit to the service. A service cannot ask for them.
- **Buttons.** The like button and the dislike button are always on the bottom of the screen,
  on all pages, with a size of 48 dp or more. Each one has a label for a screen reader. The
  button of the current vote is shown as on. At most one of the two buttons is on. The buttons
  have no number.
- **Vote.** A tap on a button that is off votes for it: it replaces the other vote, if there is
  one. A tap on a button that is on takes the vote away (`VOTE_NONE`). The client sends the
  vote as in section 6.2, and shows the result at once, with no wait for the service:
  - The vote that the user sees is the local vote, if there is one, and if not `my_vote`.
  - The client drops its local vote for a reel when the service has accepted the last vote for
    that reel and a later event with that `reel_id` comes. After that, the state of the service
    is the state that the user sees.
- **Move between reels.** A swipe up goes to the next reel and a swipe down goes to the
  previous reel. The arrow keys up and down, and the page keys, do the same. At the last reel,
  a swipe up shows `end_text` (or a short default text) with a button to go back to the first
  reel and a button to close. At the first reel, a swipe down does nothing. The feed does not
  go from the last reel to the first reel by itself. With `has_more`, the client shows that it
  loads at the last reel, and goes on when the service adds reels. If the service does not
  add reels, the user can close the feed at any time.
- **Move between pages.** A swipe to the left goes to the next page of the reel and a swipe to
  the right goes to the previous page. The arrow keys left and right do the same. A reel with
  one page has no page indicator and ignores the horizontal swipe. A reel with more pages shows
  a row of dots near the top, with the position of the current page. The user can also tap the
  left or the right edge of the page to move.
- **Video.** A video of the current page plays by itself, with no sound, in a loop, when its
  file is ready and the screen is on. It stops when it leaves the screen, when the user closes
  the feed, and when the app goes to the background. A tap on the video pauses it, and a tap
  again plays it. A button on the video turns the sound on and off. The choice of the user
  for the sound stays until the feed closes. With "reduce motion" of the system on, a video does
  not play by itself: it shows its poster with a play button.
- **Text and image.** A page that is a text or an image stays on the screen until the user
  moves. There is no timer.
- **Accessibility.** A swipe alone is never the only way. The client must give: the buttons to
  like and to dislike, an action of the screen reader for the next and the previous reel and
  for the next and the previous page, and the keys. A change of the current reel or of the
  current page is told to the screen reader with the title (or the author) and the position,
  for example "Reel 3, page 2 of 4".
- **Queue with no connection.** The client puts each vote in a local queue, in order, and sends
  the queue one vote at a time. If a send fails because the slot cannot be reached, the client
  keeps the vote and sends it again later with the same `idempotency_key`, in the same order.
  The user can go on. A vote that the service rejects with `INVALID_ARGUMENT` is dropped from
  the queue, and the user sees the state of the service again. The queue is in memory while the
  app runs. A client can replace the votes of the same reel in the queue that were not sent
  with the last one.
- **No feed.** With an empty `feed_id`, the client shows a short text that the service has no
  reels now, and waits for a `feed` event.
- **Open and close.** The feed opens from a pointer in the chat (`chat.md`, section 5.8) or
  from the menu of the conversation. The user can close it at any time and go back to the chat.
  The conversation stays open under the feed. A chat message that comes while the feed is open
  stays in the chat, with its normal notice.
- **Private.** The client sends the votes and nothing else: not the reels that the user has
  seen, not the time on a reel, not the position, not the sound choice, and not the session
  counter. The service cannot ask for them.

## 8. Limits

| Limit | Value |
|---|---|
| Reels in a feed | 200 |
| Pages of a reel | 10 |
| `feed_id`, `reel_id`, `idempotency_key` | 64 characters |
| Title of a reel | 256 bytes |
| `author` | 64 bytes |
| `caption` of a page | 512 bytes |
| Text of a text page | 2 048 bytes |
| `end_text` | 1 024 bytes |
| One `FeedEvent` | 1 MiB |
| One video | 32 MiB |
| One image or poster | 4 MiB |
| Videos kept by the client | 96 MiB in all |
| Images kept by the client | 24 MiB in all |

The client can cut a text that is longer than its limit, for display. It ignores the reels
after the 200th, and the pages after the 10th.

## 9. Errors

Errors are gRPC statuses with the reason in the trailer `reels-reason`, as `chat.md`,
section 9 (the trailer has another name, the meaning is the same).

| Status | Reason | When |
|---|---|---|
| `INVALID_ARGUMENT` | `bad_request` | A vote breaks the rules of section 6.2 |
| `UNAVAILABLE` | `busy` | The service cannot take the call now. The client tries again later |
| `UNIMPLEMENTED` | (none) | A call that this document does not define |

The rules of `chat.md`, section 9, for `DownloadFile` apply.

## 10. Conformance

### 10.1 Tests of a service

| # | Test | Expected |
|---|---|---|
| 1 | `Watch` | The first event is `feed`, with a `version` |
| 2 | A change of the feed while `Watch` is open | One event, with a `version` more than the last one |
| 3 | `SendVote` with `VOTE_LIKE` for a reel of the feed | `OK` at once, with an empty reply. No chat message is made |
| 4 | The same `SendVote` again (same key) | `OK`. The service counts one vote |
| 5 | `SendVote` with `VOTE_LIKE` with a new key, after test 3 | `OK`. Nothing changes: the service has one vote for the reel |
| 6 | `SendVote` with `VOTE_DISLIKE` after test 3 | `OK`. The like is replaced by the dislike. The user has one vote for the reel |
| 7 | `SendVote` with `VOTE_NONE` | `OK`. The vote of the user is removed, and `my_vote` is `VOTE_NONE` |
| 8 | `SendVote` for a `reel_id` or a `feed_id` that the service does not have | `OK`. Nothing changes |
| 9 | `SendVote` with an empty `idempotency_key` | `INVALID_ARGUMENT`, `bad_request` |
| 10 | After test 3, if the service sends `reel_changed` for the reel | `my_vote` is `VOTE_LIKE` |
| 11 | `DownloadFile` with the hash of a video and of an image of a page | The bytes of the file; their SHA3-256 hash is the hash |
| 12 | `Watch` twice at the same time | Both streams get the same events |

### 10.2 Tests of a client

| # | Test | Expected |
|---|---|---|
| 20 | A slot with `http2`, `grpc`, `reels` | The client can open the feed. A slot without `reels` is not a feed |
| 21 | A swipe up, then a swipe down | The next reel shows, then the first reel shows again. No call goes to the service |
| 22 | A swipe to the left on a reel with three pages | The second page shows. The dots show the position. A swipe to the left on the last page does nothing |
| 23 | A reel with one page | No dots. A horizontal swipe does nothing |
| 24 | A reel with a video, an image and a text page | Each page shows its content with the caption |
| 25 | Open the feed and look at three reels, each for 2 seconds, and go back to the first | The counter shows 3 reels. The time is the time on screen. The reel that the user sees again does not count again |
| 26 | A tap on the like button | One `SendVote` with `VOTE_LIKE`. The button is on, at once |
| 27 | A tap on the dislike button when like is on | One `SendVote` with `VOTE_DISLIKE`. Dislike is on and like is off |
| 28 | A tap on the button that is on | One `SendVote` with `VOTE_NONE`. The button is off |
| 29 | After test 26, a `reel_changed` with `my_vote` `VOTE_LIKE` | The button stays on. Nothing else changes |
| 29h | Leave a reel after 10 seconds or more | Its attention is 100 % |
| 29i | Leave three reels after 10 s, 5 s and 0 s | The attention is 50 % (the mean of 100 %, 50 % and 0 %). With one reel that is current now, it is not in the mean |
| 29j | Leave 15 reels, the first 5 after 0 s and the last 10 after 10 s | The attention is 100 % (only the last 10 left reels count) |
| 29k | A new session, with no left reel | The attention shows `–` |
| 29l | Leave a reel, go back to it, and stay again | The stays of the reel are added, with a maximum of 10 s for the rule |
| 29m | The app in the background in the middle of a reel | The stay does not grow in the background |
| 29n | The attention of 5 % and of 100 % | The two numbers have the same style, with no color or icon that judges |
| 29a | Pass 5 reels in less than 1 second each | The counter does not count them |
| 29b | Put the app in the background for 5 minutes, then come back | The time of the counter has not grown in the background |
| 29c | Close the feed, open it again after 2 minutes, and again after 11 minutes | After 2 minutes, the session goes on (same reels and time). After 11 minutes, it starts at 0 reels and 0:00 |
| 29d | A feed with `has_more`. The user reaches the last reel, and the service adds reels | The client shows that it loads, then shows the new reels. `end_text` does not show |
| 29e | The service removes the old reels of an endless feed | The counter does not go down. The current reel does not change |
| 29f | A service that sends no field for the counter, and one that tries to send other data | The counter shows in the same way. The client sends the service no data of the counter |
| 29g | Any session | The client does not stop, lock or slow the feed because of the counter. With the reminder off, no notice shows. With a limit set by the user, one notice shows when the session reaches it, and the user can dismiss it and go on |
| 30 | No connection, three votes on three reels, then the connection comes back | Three votes, in order, each with its first key |
| 31 | A video on the current page | It plays with no sound, in a loop. It stops when the user moves to another reel or page, and when the app goes to the background |
| 32 | The button for sound on a video | The sound turns on and off. The choice stays on the next videos until the feed closes |
| 33 | "Reduce motion" of the system is on | A video does not play by itself: its poster shows with a play button |
| 34 | A file that is not in the set of section 6.3 | No `DownloadFile` for it |
| 35 | A video with a wrong hash | The video does not play. The page shows the poster and the reel stays usable |
| 36 | A `feed` event with a new `feed_id` | The new feed shows from its first reel. The local votes and the position of the old feed are dropped |
| 37 | `reel_changed` for the current reel while the user looks at it | The reel changes. The current reel and the current page do not change |
| 38 | The current reel is removed | The next reel shows. If there is none, the last reel shows |
| 39 | An event with an old `version` | No change |
| 40 | The user is at the last reel and swipes up | `end_text` shows, with the buttons to go to the first reel and to close |
| 41 | All the features with a screen reader | The like and dislike buttons, the actions for the next and the previous reel and page, and the position text are available. No move needs a swipe |
| 42 | The whole session | The service gets only `Watch`, `SendVote` and `DownloadFile` calls. The votes are the only data of the user |

## 11. Changes to the interface

The tag is `reels` and it has no version. This document does not number versions of the
interface: it changes with the descriptor of the service (`Service.Api`). The rules of
`chat.md`, section 12, apply: a new field is optional and has a new number; a new value of `ReelTone` is permitted, because a
client that does not know it uses the default value of its set (section 5.4). A new kind of
page is a new member of the `oneof content` of `ReelPage`. A client that does not know it drops
the page (section 5.3), so a service must not make a reel that needs it.

## 12. Reference service

There is no reference service yet. The echo service (celaut-basics/echo-chat) can get a third
slot with the stack `http2`, `grpc`, `reels`, and a command `/reels` that makes an answer with
a `slot_link` to it. The feed of the reference service must have at least: a reel with one
image, a reel with a video and a text page, a reel with four pages of the three kinds, a reel
whose `my_vote` changes with each vote, a reel with a video that is 30 MiB or more, and an
endless mode (`has_more`) that adds reels and removes old ones.

## 13. Not in this proposal

The following are not in this proposal. Each one can come later as an optional field.

- Comments and shares. Only the vote goes to the service.
- The number of votes of other users (likes and dislikes of the reel). A service can put them
  in the `caption` of a page if it wants. This proposal gives it no field, because the counter
  of the top is for the awareness of the user about the time and not about the success of a
  reel.
- A limit of the feed that the client or the service sets for the user. A limit is a choice of
  the user, and it is a reminder only (section 7).
- A second reaction (for example a heart) or a vote with more than two values.
- Subtitles for a video, and more than one audio track.
- A video that plays from a stream before the whole file is on the phone. This needs a read of
  a part of a file in `FileService`, which `chat.md` does not have.
- A timer for the pages, and the next reel by itself at the end of a video.
- A vote that the user can see for the whole feed, and a sorting of the feed by the client.
- Effects of the client such as sounds, haptics or transitions for the swipes. They are a
  matter of the client, as `cards.md`, section 13, and do not change the wire.

## 14. History

| Date | Change |
|---|---|
| 2026-12-20 | Proposal. The interface `reels`: slot `http2`, `grpc`, `reels`; `Watch` with versioned events (`feed`, `reels_added`, `reels_removed`, `reel_moved`, `reel_changed`); `SendVote` with `idempotency_key`, where the vote is a state (`VOTE_NONE`, `VOTE_LIKE`, `VOTE_DISLIKE`); reels with 1 to 10 pages (video, image, text) that the user moves with a horizontal swipe, and a vertical swipe between reels; a session counter that the client makes (reels seen, time and attention) at the top, which informs the user and does not limit the feed, and the two buttons at the bottom; endless feeds with `has_more`; files by hash with `FileService` of `chat.proto`; the client queue; the tests of section 10. The pointer from the chat is the `slot_link` of `chat.md`, section 5.8 |
