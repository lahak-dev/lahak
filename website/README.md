# lahak.dev

The static landing page for [Lahak](https://github.com/meirkriheli/lahak), the
batteries-included web framework for Rust.

## Preview

From the repository root, no build step is required:

```shell
python3 -m http.server --directory website 8000
```

Open <http://localhost:8000>.

## Structure

```text
website/
  index.html                 # the whole page
  _headers                   # strict CSP and security headers (Cloudflare/Netlify)
  robots.txt
  sitemap.xml
  assets/
    css/site.css             # design tokens, layout, light/dark themes
    js/theme.js              # pre-paint theme + no-JS handling
    js/site.js               # nav, copy buttons, reveal animations
    fonts/                   # self-hosted OFL fonts + licenses
    img/favicon.svg           # ember lead bird on the graphite tile
    img/apple-touch-icon.svg  # full flock on the graphite tile (source)
    img/apple-touch-icon.png
    img/mark.svg              # floating flock, transparent
    img/logo.svg              # flock + lahak lockup
    img/og.svg, og.png        # social card (1200×630)
```

## Design notes

- **The flock mark:** three curved bird strokes in formation — an ember lead
  and two neutral followers. Lahak also means flock; the framework is many parts
  moving as one. The header and social card use the floating flock; the favicon
  is the ember lead bird; the app icon is the full flock on the graphite tile.
  The footer carries the Hebrew wordmark. The name means a band, an ensemble, a
  flock, from a root meaning to gather or assemble.
- **Tagline:** “One band. One binary.”
- **Default theme:** dark. The toggle stores an explicit preference in
  `localStorage`; without JavaScript the page stays dark and the toggle is
  hidden.
- **No-JS:** content is visible, navigation works, and links remain usable. Only
  the theme toggle, mobile menu, and copy buttons depend on JavaScript.
- **CSP:** the policy is strict (`script-src 'self'`, `style-src 'self'`). Do not
  add inline scripts, inline styles, or external resources without updating both
  `_headers` (for Cloudflare Pages/Netlify) and
  [`deploy/nginx/lahak.conf.example`](../deploy/nginx/lahak.conf.example) (for
  nginx) at the same time. JSON-LD is a data block and is exempt from
  `script-src`.
- The standalone `mark.svg` and `logo.svg` are drawn for dark backgrounds. The
  site inlines the mark so it follows the active theme.

## Deploying with nginx

The landing page is static; the docs are an mdBook. From the repository root,
build the docs first:

```shell
cd docs
mdbook build
```

That writes `docs/book/`. The host is expected to serve:

- <https://lahak.dev> → `website/`
- <https://docs.lahak.dev> → `docs/book/`

A sample configuration is in
[`deploy/nginx/lahak.conf.example`](../deploy/nginx/lahak.conf.example). Copy it
to `/etc/nginx/sites-available/lahak.conf`, adjust the `root` and
`ssl_certificate*` paths for your host, symlink it into
`/etc/nginx/sites-enabled/`, then run:

```shell
sudo nginx -t && sudo systemctl reload nginx
```

The config covers the HTTP-to-HTTPS redirect, the `www` redirect, the strict CSP
for the landing page, and a slightly relaxed header set for the docs (mdBook
uses inline scripts and styles).

`_headers` remains in the tree for static hosts that support it (Cloudflare
Pages, Netlify). nginx ignores it; the `add_header` directives in the sample
config are the authoritative copy. HTML is served `no-cache`; assets are cached
for one hour.

## Regenerating images

The social card and touch icon are rendered from SVG. With `rsvg-convert` and
the fonts in this directory:

```shell
rsvg-convert -w 1200 -h 630 website/assets/img/og.svg -o website/assets/img/og.png
rsvg-convert -w 180 -h 180 website/assets/img/apple-touch-icon.svg \
  -o website/assets/img/apple-touch-icon.png
```

If `rsvg-convert` cannot find Space Grotesk or Noto Sans Hebrew, install the TTF
files or point Fontconfig at a directory containing them.

## Editing the version

`v0.1.0` currently appears in:

- the hero eyebrow in `index.html`
- the `SoftwareSourceCode` JSON-LD in `index.html`
- the social card source, `assets/img/og.svg`

Update all three, then regenerate `og.png`.

## Fonts

Space Grotesk, Inter, JetBrains Mono, and Noto Sans Hebrew are self-hosted Latin
and Hebrew subsets under the SIL Open Font License. Their license files are in
`assets/fonts/`.
