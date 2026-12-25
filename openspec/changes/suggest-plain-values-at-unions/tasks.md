## 1. Language service

- [x] 1.1 Match a named value to the unions whose implicit case's field it fits.
- [x] 1.2 Leave out, at those unions, the values whose type the checker doesn't know there.
- [x] 1.3 Mark a suggestion that fits a union as a plain value.
- [x] 1.4 Tests, one of them writing every name offered at a `fill`.

## 2. Viewer

- [x] 2.1 Open the implicit case's field editor from Replace with value, and leave out a case that would
      change meaning.
- [x] 2.2 Tests for a plain, an unset and a tokened `fill`, and for unions over a spacing and a union.

## 3. Docs and verify

- [x] 3.1 Update the tokens tutorial, the viewer README, `specs/future.md` and the visual test cases.
- [x] 3.2 The named-values browser check covers a plain paint.
- [x] 3.3 Language service, viewer, wasm and playground tests, format, clippy.
- [x] 3.4 Independent review, its findings fixed and verified.
