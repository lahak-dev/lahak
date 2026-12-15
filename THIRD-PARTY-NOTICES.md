# Third-party notices

Lahak bundles the following third-party assets. Their licenses are reproduced
below.

## Pico CSS

Pico CSS v2.1.1 — <https://picocss.com>

Bundled as `crates/lahak-core/assets-src/css/pico.css` and
`crates/lahak-admin/assets-src/css/pico.css`, and served minified as
`pico.min.css`.

MIT License

Copyright (c) 2019-2024 Pico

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

## htmx

htmx v2.0.2 — <https://htmx.org>

Bundled as `crates/lahak-core/assets-src/js/htmx.min.js` and
`crates/lahak-admin/assets-src/js/htmx.min.js`, and served as `htmx.min.js`.

Zero-Clause BSD

Permission to use, copy, modify, and/or distribute this software for
any purpose with or without fee is hereby granted.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL
WARRANTIES WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES
OF MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE
FOR ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY
DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN
AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT
OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

## MPL-2.0 build dependencies

`lahak-assets-build` depends on crates licensed under the Mozilla Public
License 2.0:

- `cssparser`
- `cssparser-color`
- `cssparser-macros`
- `dtoa-short`
- `lightningcss`
- `lightningcss-derive`
- `parcel_selectors`
- `selectors`

MPL-2.0 is a file-level copyleft license. These crates are used unmodified as
dependencies; their license does not apply to Lahak's own source code. If you
modify any of these crates, the modified files must remain under MPL-2.0 and
their source must be made available.
