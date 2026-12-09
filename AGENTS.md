# Repository instructions

- Android and Windows always ship the SAME version number. Never release one platform alone: bump `version` in `build.gradle.kts` and `windows/build.gradle.kts`, `windows/installer/K4Audio.iss` and the Android `versionCode` together, publish the APK and the Windows installer in the same GitHub release, and update the README download table and the website to that one version.
