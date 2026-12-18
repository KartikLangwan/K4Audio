# Repository instructions

- Android and Windows always ship the SAME version number. Never release one platform alone: bump `version` in `build.gradle.kts` and `windows/build.gradle.kts`, `windows/installer/K4Audio.iss` and the Android `versionCode` together, publish the APK and the Windows installer in the same GitHub release, and update the README download table and the website to that one version.
- **No GitHub push/release/publish until the user explicitly says so.** Local edits, commits and builds are fine; pushing to any remote is not.
- **All work stays inside this repository folder** (`K4Audio-main`). Do not create project files outside it; build outputs belong in the normal `build/` folders here.
- **Log every task in `WORKLOG.md`** (same folder): date, what was done, files changed, what verification actually ran and its honest result (not-run ≠ pass), and anything deliberately deferred with the reason. Update it in the same session as the work, not later.
- Verify findings against current code before acting on them: `docs/audit/*.md` and the dated `docs/AUDIT-*.md` files are historical snapshots (mostly already fixed), not the current backlog.
- Ponytail mode: laziest correct fix wins — reuse what exists, stdlib/native first, shortest working diff. Never simplify away input validation at trust boundaries, error handling that prevents data loss, or anything the user explicitly asked for.
