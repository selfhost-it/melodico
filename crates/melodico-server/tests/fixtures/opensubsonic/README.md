# OpenSubsonic schemas

The JSON schemas of the OpenSubsonic API that the compatibility suites of the apps
(`tests/subsonic_app_*.rs`) check the answers of `/rest` against, with
`tests/common/schema.rs`.

- Source: <https://github.com/opensubsonic/open-subsonic-api>, directory `openapi/schemas`, commit
  `dfbfccf427c2dd33f6a9effd68a5de427c2aec83`.
- License: Apache 2.0, in [LICENSE](LICENSE). The files are copied unchanged.
- Only the schemas the suites use are here, with those they reference. To check a new answer, copy
  its schema and every schema it references (`$ref`) from the same commit, or move every file to a
  newer commit at once.
