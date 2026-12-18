# Audio-key status (`audio key error 0 1`) — researched 2026-12-14, re-checked online 2026-12-14 (status unchanged: #1649 still open, last activity 2026-11-19; #1735 still closed as duplicate)

**Verdict: it depends on the account, not on the librespot version — and for
newer accounts there is currently no workaround.** Current master and the
latest release (0.8.0, crates.io 2025-11-10) both fail the same way on
affected accounts. Older/pre-existing accounts that have played on an
eSDK v1 device within the last year reportedly still work. Premium alone
is not sufficient.

## Sources

- librespot README (current `dev`, fetched 2026-12-14):
  <https://github.com/librespot-org/librespot> — maintainer warning:
  "Spotify has changed its audio DRM/key delivery mechanism. Accounts
  created after an apparent cutoff date can no longer obtain the audio
  decryption keys required by librespot. This affects all librespot
  versions, and playback will fail with `audio key error 0 1`. No
  workaround is currently known. This is a Spotify-side restriction, not
  a librespot configuration issue."
- Issue #1649 "Audio key error" (opened 2025-11-21, open/pinned):
  <https://github.com/librespot-org/librespot/issues/1649>
  - Pinned maintainer update (2026-11-19) quoting an apparently official
    Spotify response (via devgianlu/go-librespot#279 and Volumio forum):
    "these devices are being phased out for security reasons. Currently,
    only accounts that have played on an eSDK v1 device within the last
    year can continue to use them; new accounts can unfortunately no
    longer be enabled."
- Issue #1735 (closed as duplicate of #1649, 2026-08-04):
  <https://github.com/librespot-org/librespot/issues/1735> — same machine,
  same binary (0.8.0/master): an older Premium Family account plays fine;
  a Premium account created 2026-06-28 fails every track with
  `error audio key 0 1` while auth/metadata succeed. A second reporter
  confirms old vs. new account behaviour.
- PR #1869 "playback: fail fast when the audio key is refused…"
  (open, 2026-11-13): <https://github.com/librespot-org/librespot/pull/1869>
  — explicitly **does not fix #1649**. Distinguishes code `1` (permanent
  refusal on every track of an affected account; retrying/waiting never
  helps) from code `2` (transient rate-limit bursts; addressed by pacing
  PRs #1763/#1844). #1869 only makes refused tracks fail in ~1 s instead
  of downloading the whole encrypted file (~5 s) and misreporting a
  decoder error. Not in the 0.8.0 release.
- Releases checked: librespot-playback 0.8.0 is the newest crates.io
  version (2025-11-10); no later release exists as of 2026-12-14.

## What this means for this POC / K4 Audio

| User's account | Expected result with this POC |
|---|---|
| Older account that has used Spotify on an eSDK v1 device (e.g. older librespot/ncspot/spotify-player/Volumio setup) within the last year | Login + full-track playback should work. **Unverified here** — needs the user's interactive OAuth (RUN.md). |
| Newer account (created after Spotify's unknown cutoff, reports cluster from late 2025 on) | Auth and metadata/search should work; every track fails to load: log shows `error audio key 0 1` → `Unable to load key, continuing without decryption` → decoder end-of-stream → track skipped. In this POC that surfaces as `PocEvent::Unavailable`. No config fix exists. |
| Unknown which | Run the one-track test in RUN.md first. That single result gates any integration work. |

Do not attempt to circumvent this: it would mean defeating Spotify's
key-delivery DRM, which is out of scope for this project. If the user's
account is ineligible, full Spotify playback via librespot is not
available to them, and the existing behaviour (`windows-tauri/API.md`:
Spotify ids resolved to whole-song YouTube/Saavn matches, Spotify's own
~30 s preview only as a temporary last resort, never downloaded) stays
the correct fallback.

Dates above are as reported in the cited GitHub pages; the exact account
cutoff date is not published by Spotify.
