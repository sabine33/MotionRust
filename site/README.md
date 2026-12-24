# MotionRust website

Static landing page for MotionRust, deployed to **Cloudflare Pages** from this
directory. No build step or third-party JS is required.

## Files

| File | Purpose |
| :-- | :-- |
| `index.html` | Landing page: hero, capabilities, examples, install, comparisons, docs, FAQ. Includes SEO metadata and JSON-LD (`SoftwareApplication`, `WebSite`, `FAQPage`, `Person`). |
| `styles.css` / `app.js` | Styling and small progressive enhancements (copy buttons, FAQ accordion, footer year). |
| `install.sh` | One-line installer served at `https://<site>/install.sh`. Supports Linux x86_64/aarch64 and macOS Intel/Apple Silicon with SHA-256 verification. |
| `assets/` | Screenshots, Open Graph image (`og-image.png`) and favicon. |
| `robots.txt` / `sitemap.xml` / `llms.txt` | Crawler and AI-discovery files. |
| `_headers` | Cloudflare Pages security and cache headers. |
| `404.html` | Custom not-found page. |

## Deploying with Cloudflare Pages (GitHub Actions)

The workflow `.github/workflows/cloudflare-pages.yml` deploys this folder on
every push that touches `site/**`, and can be run manually.

1. Create a Cloudflare API token at **Cloudflare dashboard → My Profile → API
   Tokens → Create Token** with permissions:
   - `Account → Cloudflare Pages → Edit`
   - `Account → Account Settings → Read`
   - `User → User Details → Read`
2. Copy your **Account ID** from **Workers & Pages → Overview**.
3. Add GitHub repository secrets (**Settings → Secrets and variables → Actions**):
   - `CLOUDFLARE_API_TOKEN`
   - `CLOUDFLARE_ACCOUNT_ID`
4. Optional repository **variable** `CLOUDFLARE_PAGES_PROJECT` (defaults to
   `motionrust`). Change it if that project name is already taken in your
   Cloudflare account.
5. Run the **Deploy Website (Cloudflare Pages)** workflow manually, or push a
   change under `site/`.

The workflow creates the Pages project on first run if it doesn't exist and
deploys with `wrangler pages deploy site --project-name=... --branch=main`.
Until the two secrets are set, the workflow skips cleanly without failing.

### Custom domain

After the first deployment, add your domain in **Cloudflare → Workers & Pages →
<motionrust> → Custom domains**. Then replace `https://motionrust.pages.dev`
with your domain in:

- `site/index.html` (canonical, Open Graph, Twitter, JSON-LD URLs)
- `site/robots.txt`, `site/sitemap.xml`, `site/llms.txt`
- `README.md` install commands

Cloudflare Pages provides automatic HTTPS and global CDN caching.

## Local preview

```bash
cd site
python3 -m http.server 8080
# open http://localhost:8080
```

The main repo CI validates examples and Rust code; it does not require this
folder to build. `Cargo.toml` excludes `site/` from published crates.

## SEO notes

- Descriptive `<title>`, meta description, keywords, canonical URL, Open Graph
  and Twitter cards, plus a 1200×630 `og-image.png`.
- Structured data in JSON-LD: `SoftwareApplication`, `WebSite`, `Person` and
  `FAQPage` matching the visible FAQ.
- `robots.txt`, `sitemap.xml` and `llms.txt` for search engines and AI answer
  engines.
- Semantic HTML, accessible labels/skip link, responsive layout, no external
  fonts/scripts, and strong Core Web Vitals (single small CSS/JS, optimized
  PNGs with width/height/lazy loading).
- Content targets natural search terms: declarative video renderer, YAML/JSON
  video generator, Rust motion graphics, code-based animation, programmatic
  video, Remotion/Motion Canvas/Manim alternatives, offline/no-GPU renderer.
