# Notice

This skill started from the `cpp-coding-standards` skill of the ECC project ("Everything Claude Code",
MIT licence, Copyright (c) 2026 Affaan Mustafa), supplied by the maintainer of this kit. Its outline
(one section per area of the C++ Core Guidelines, a rule table, an example and a checklist) is kept.

Changes made for Brainiac on 2026-11-25:

- Every rule number and title was checked against the C++ Core Guidelines source
  (https://github.com/isocpp/CppCoreGuidelines, document dated Jun 14, 2026). All cited rules exist;
  twelve titles that had been shortened were restored to the official wording.
- The examples were rewritten and compiled without warnings on GCC 16.2, Clang 23.1 and MSVC 19.51
  as C++20.
- Corrections: the example that made a data member `const` (against rule C.12) was replaced and the
  difference between Con.4 and C.12 explained; constants are no longer named in ALL_CAPS (NL.9); the
  magic `3.14159` became `std::numbers::pi`; the copy assignment is safe when allocation throws; the
  resource example no longer relies on a function MSVC rejects.
- Additions: the standard each feature needs, the rules for code that cannot use exceptions (E.25 to
  E.27), what the guidelines say about `#pragma once` (SF.8) and about naming being a default only
  (NL.10), R.23, C.12, ES.49, and precedence of the repo's own rules.

Rule titles are quoted from the C++ Core Guidelines, edited by Bjarne Stroustrup and Herb Sutter; see
that repository for its licence. The explanatory text and the examples are this kit's own.

---

MIT License

Copyright (c) 2026 Affaan Mustafa

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
