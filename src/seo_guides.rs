//! Pressmark HTML Sitemap, Buyer Guides Hub & Statutory Document Guides
//!
//! Author: Daniel Hallman

use crate::models::DocumentType;
use crate::seo_pages::{html_escape, render_seo_shell};
use crate::state_laws::all_state_lease_profiles;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Redirect, Response};
use std::collections::BTreeSet;

pub struct GuideMeta {
    pub slug: &'static str,
    pub title: &'static str,
    pub seo_title: &'static str,
    pub seo_desc: &'static str,
    pub badge: &'static str,
    pub summary: &'static str,
}

pub const GUIDES: &[GuideMeta] = &[
    GuideMeta {
        slug: "security-deposit-return-letter",
        title: "Security Deposit Return Letter Template & State Deadlines",
        seo_title: "Security Deposit Return Letter Template & Deadlines · Pressmark",
        seo_desc: "Check state security deposit return deadlines, required deduction itemization, and generate a compliant disposition PDF or letter.",
        badge: "Landlord & Property Guide",
        summary: "Statutory return windows, itemized deduction rules, and state-by-state disposition templates for landlords and property managers.",
    },
    GuideMeta {
        slug: "triple-net-nnn-lease-guide",
        title: "Triple-Net (NNN) Lease Guide: Base Rent, CAM, Tax & Insurance",
        seo_title: "What Is a Triple-Net (NNN) Lease? Calculator & Template · Pressmark",
        seo_desc: "Learn how commercial triple-net (NNN) leases split base rent, CAM, property taxes, and insurance per square foot, and export an NNN lease PDF.",
        badge: "Commercial Real Estate",
        summary: "How monthly and annual NNN pass-throughs work per square foot, plus direct links to the NNN calculator and lease generator.",
    },
    GuideMeta {
        slug: "non-disclosure-agreement-template",
        title: "Non-Disclosure Agreement (NDA) Template: Mutual & One-Way Clauses",
        seo_title: "Non-Disclosure Agreement (NDA) Form Template & Checklist · Pressmark",
        seo_desc: "Review the required sections of a mutual or one-way non-disclosure agreement (NDA) and compile a ready-to-sign vector PDF or shareable e-sign link.",
        badge: "Contracts & Confidentiality",
        summary: "Scope definitions, exclusions, term limits, governing law, and execution blocks for mutual and one-way NDAs.",
    },
    GuideMeta {
        slug: "pdf-invoice-api-and-mcp-guide",
        title: "PDF Invoice API, Stripe QR Payment Links & MCP Automation",
        seo_title: "PDF Invoice Generator API, Stripe QR & MCP Guide · Pressmark",
        seo_desc: "Generate vector PDF invoices over REST or Streamable HTTP MCP, attach Stripe payment QR codes, and convert estimates to paid receipts.",
        badge: "API & Agent Automation",
        summary: "Examples for REST POST /api/v1/generate, billing lifecycle transitions, Stripe QR links, and zero-key MCP integration.",
    },
];

pub fn all_sitemap_paths() -> BTreeSet<String> {
    let mut paths = BTreeSet::new();
    for p in [
        "/",
        "/calculators",
        "/calculators/commercial-nnn-lease",
        "/calculators/late-fee-invoice",
        "/calculators/rent-increase-notice",
        "/calculators/security-deposit-return",
        "/docs",
        "/guides",
        "/pricing",
        "/privacy",
        "/sitemap",
        "/templates",
        "/terms",
    ] {
        paths.insert(p.to_string());
    }
    for guide in GUIDES {
        paths.insert(format!("/guides/{}", guide.slug));
    }
    for item in DocumentType::all() {
        paths.insert(format!("/templates/{}", item.url_slug()));
    }
    for sp in all_state_lease_profiles() {
        for suf in [
            "residential-lease",
            "security-deposit-disposition",
            "rent-increase-notice",
            "notice-to-vacate",
        ] {
            paths.insert(format!("/templates/{}-{}", sp.slug, suf));
        }
    }
    for extra_slug in [
        "florida-eviction-notice",
        "texas-quitclaim-deed",
        "new-york-room-rental-lease",
        "california-eviction-notice",
        "tennessee-property-deed",
    ] {
        paths.insert(format!("/templates/{}", extra_slug));
    }
    paths
}

pub async fn handle_html_sitemap() -> impl IntoResponse {
    let paths = all_sitemap_paths();
    let mut core_links = String::new();
    let mut template_links = String::new();

    for path in &paths {
        let label = if path == "/" {
            "Pressmark Studio (Home)".to_string()
        } else {
            path.trim_start_matches('/').replace('/', " / ")
        };
        let chip = format!(
            "<a class=\"pm-chip\" href=\"{href}\">{label}</a>",
            href = html_escape(path),
            label = html_escape(&label)
        );
        if path.starts_with("/templates/") {
            template_links.push_str(&chip);
        } else {
            core_links.push_str(&chip);
        }
    }

    let json_ld = r#"<script type="application/ld+json">{"@context":"https://schema.org","@type":"CollectionPage","name":"Pressmark HTML Sitemap","url":"https://pressmark.dev/sitemap","description":"Complete directory of Pressmark Studio templates, state statutory lease pages, calculators, guides, and documentation."}</script>"#;

    let body = format!(
        r#"<section class="pm-hero">
      <span class="pm-eyebrow">Site Directory · {total} Indexable URLs</span>
      <h1>Pressmark HTML Sitemap</h1>
      <p class="pm-lead">Direct links to every Pressmark Studio hub, statutory calculator, document guide, and all 266 template and state-law pages. Machine crawlers can also fetch <a href="/sitemap.xml">/sitemap.xml</a>.</p>
    </section>
    <section class="pm-card" style="margin-bottom:24px;">
      <h2>Core Pages, Calculators &amp; Guides</h2>
      <div class="pm-chip-grid">{core_links}</div>
    </section>
    <section class="pm-card">
      <h2>All Document Templates &amp; 50-State Lease Pages (Alphabetical)</h2>
      <div class="pm-chip-grid">{template_links}</div>
    </section>"#,
        total = paths.len(),
    );

    Html(render_seo_shell(
        "HTML Sitemap · All Templates, Guides & Calculators · Pressmark",
        "Browse the complete HTML sitemap for Pressmark Studio, including all 57 document templates, 50-state statutory lease pages, calculators, and guides.",
        "https://pressmark.dev/sitemap",
        "",
        json_ld,
        &body,
    ))
}

pub async fn handle_guides_hub() -> impl IntoResponse {
    let cards: String = GUIDES
        .iter()
        .map(|g| {
            format!(
                "<a class=\"pm-card\" href=\"/guides/{slug}\" style=\"color:inherit;\">\
                 <span class=\"pm-badge-ok\">{badge}</span>\
                 <h3>{title}</h3>\
                 <p style=\"margin:0;color:var(--muted);font-size:14px;\">{summary}</p>\
                 <span style=\"font-size:13px;font-weight:600;color:var(--brand);\">Read guide →</span>\
                 </a>",
                slug = g.slug,
                badge = html_escape(g.badge),
                title = html_escape(g.title),
                summary = html_escape(g.summary),
            )
        })
        .collect();

    let json_ld = r#"<script type="application/ld+json">{"@context":"https://schema.org","@type":"CollectionPage","name":"Pressmark Document & API Guides","url":"https://pressmark.dev/guides","description":"Practical guides for security deposit return letters, triple-net (NNN) leases, non-disclosure agreements, and PDF invoice API integration."}</script>"#;

    let body = format!(
        r#"<section class="pm-hero">
      <span class="pm-eyebrow">Practical Reference Guides</span>
      <h1>Document, Lease &amp; PDF API Guides</h1>
      <p class="pm-lead">Step-by-step references on state deposit deadlines, commercial triple-net calculations, confidentiality agreements, and generating vector PDFs over REST or MCP.</p>
      <div class="pm-cta-row">
        <a href="/templates" class="pm-btn pm-btn-primary">Browse 57 Templates</a>
        <a href="/calculators" class="pm-btn pm-btn-secondary">Open Calculators</a>
      </div>
    </section>
    <div class="pm-grid-2">{cards}</div>"#
    );

    Html(render_seo_shell(
        "Document, Lease & PDF API Guides · Pressmark",
        "Read practical guides on security deposit return letters, triple-net NNN leases, NDA templates, and PDF invoice API automation.",
        "https://pressmark.dev/guides",
        "guides",
        json_ld,
        &body,
    ))
}

pub async fn handle_guide_trailing(Path(slug): Path<String>) -> Response {
    let clean = slug.trim_end_matches(['/', '.', ',', ':', ';']);
    Redirect::permanent(&format!("/guides/{}", clean)).into_response()
}

pub async fn handle_guide_detail(Path(slug): Path<String>) -> Response {
    let Some(guide) = GUIDES.iter().find(|g| g.slug == slug) else {
        return (
            StatusCode::NOT_FOUND,
            Html("<h1>404 · Guide Not Found</h1><p><a href=\"/guides\">View all Pressmark guides</a></p>".to_string()),
        )
            .into_response();
    };

    let canonical_url = format!("https://pressmark.dev/guides/{}", guide.slug);
    let json_ld = format!(
        r#"<script type="application/ld+json">{{"@context":"https://schema.org","@graph":[{{"@type":"BreadcrumbList","itemListElement":[{{"@type":"ListItem","position":1,"name":"Guides","item":"https://pressmark.dev/guides"}},{{"@type":"ListItem","position":2,"name":"{title}","item":"{url}"}}]}},{{"@type":"Article","headline":"{title}","description":"{desc}","url":"{url}","image":"https://pressmark.dev/assets/pressmark-og-1200x630.png","author":{{"@type":"Person","name":"Daniel Hallman","url":"https://danielhallman.com/"}},"publisher":{{"@type":"Organization","name":"Moosh Works","url":"https://mooshworks.com/"}}}}]}}</script>"#,
        title = html_escape(guide.title),
        desc = html_escape(guide.seo_desc),
        url = html_escape(&canonical_url),
    );

    let body = match guide.slug {
        "security-deposit-return-letter" => render_deposit_guide(),
        "triple-net-nnn-lease-guide" => render_nnn_guide(),
        "non-disclosure-agreement-template" => render_nda_guide(),
        "pdf-invoice-api-and-mcp-guide" => render_api_guide(),
        _ => String::new(),
    };

    Html(render_seo_shell(
        guide.seo_title,
        guide.seo_desc,
        &canonical_url,
        "guides",
        &json_ld,
        &body,
    ))
    .into_response()
}

fn render_deposit_guide() -> String {
    let sample_codes = ["CA", "FL", "IL", "NY", "TN", "TX", "WA"];
    let rows: String = all_state_lease_profiles()
        .iter()
        .filter(|sp| sample_codes.contains(&sp.code))
        .map(|sp| {
            format!(
                "<tr><td><a href=\"/templates/{slug}-security-deposit-disposition\"><strong>{name} ({code})</strong></a></td><td>{statute}</td><td>{cap}</td><td>{deadline}</td></tr>",
                slug = sp.slug,
                name = html_escape(sp.name),
                code = sp.code,
                statute = html_escape(sp.governing_statute),
                cap = html_escape(sp.deposit_cap),
                deadline = html_escape(sp.return_deadline),
            )
        })
        .collect();

    format!(
        r#"<section class="pm-hero">
      <span class="pm-eyebrow">Landlord &amp; Property Guide</span>
      <h1>Security Deposit Return Letter Template &amp; State Deadlines</h1>
      <p class="pm-lead">When a tenant moves out, most states require a written accounting of any deductions alongside the remaining deposit within a fixed statutory deadline.</p>
      <div class="pm-cta-row">
        <a href="/calculators/security-deposit-return" class="pm-btn pm-btn-primary">Open Deposit Return Calculator</a>
        <a href="/templates/security-deposit-disposition" class="pm-btn pm-btn-secondary">Generate Disposition PDF</a>
      </div>
    </section>
    <article class="pm-card" style="margin-bottom:24px;">
      <h2>What Every Security Deposit Return Letter Needs</h2>
      <p><strong>1. Move-out and postmark dates:</strong> Record the exact date possession ended and the date the letter is mailed or delivered.</p>
      <p><strong>2. Original deposit held:</strong> State the full starting security deposit collected under the lease before deductions.</p>
      <p><strong>3. Itemized repair and cleaning charges:</strong> List each deduction separately with its dollar amount rather than lumping repairs into one line. Ordinary wear and tear is generally non-deductible.</p>
      <p><strong>4. Net refund or balance due:</strong> Show the arithmetic clearly so the tenant can verify the refund check or remaining balance.</p>
      <h3>Sample State Statutory Return Deadlines</h3>
      <div class="pm-table-wrap">
        <table>
          <thead><tr><th>State Disposition Template</th><th>Governing Statute</th><th>Deposit Cap</th><th>Return Deadline</th></tr></thead>
          <tbody>{rows}</tbody>
        </table>
      </div>
      <p style="margin-top:16px;">Need another state? Browse all 51 jurisdictions in the <a href="/templates">template directory</a> or run <a href="/templates/california-security-deposit-disposition">California Security Deposit Disposition</a> directly.</p>
    </article>"#
    )
}

fn render_nnn_guide() -> String {
    r#"<section class="pm-hero">
      <span class="pm-eyebrow">Commercial Real Estate Guide</span>
      <h1>Triple-Net (NNN) Lease Guide: Base Rent, CAM, Tax &amp; Insurance</h1>
      <p class="pm-lead">In a commercial triple-net (NNN) lease, the tenant pays base rent plus their proportionate share of three operating expense categories: property taxes, building insurance, and common area maintenance (CAM).</p>
      <div class="pm-cta-row">
        <a href="/calculators/commercial-nnn-lease" class="pm-btn pm-btn-primary">Open NNN Lease Calculator</a>
        <a href="/templates/commercial-nnn-lease" class="pm-btn pm-btn-secondary">Generate NNN Lease PDF</a>
      </div>
    </section>
    <article class="pm-card" style="margin-bottom:24px;">
      <h2>How Monthly NNN Occupancy Cost Is Calculated</h2>
      <p>Landlords and brokers quote NNN rates in <strong>dollars per rentable square foot per year</strong> (<code>$/SqFt/yr</code>). Convert the annual rate to monthly rent by multiplying total square footage by the combined annual rate and dividing by 12.</p>
      <h3>Worked Example: 3,200 SqFt Retail Suite</h3>
      <ul>
        <li><strong>Base Rent:</strong> 3,200 SqFt × $28.00/SqFt/yr = $89,600/yr ($7,466.67/mo)</li>
        <li><strong>CAM Pass-Through:</strong> 3,200 SqFt × $4.50/SqFt/yr = $14,400/yr ($1,200.00/mo)</li>
        <li><strong>Property Taxes:</strong> 3,200 SqFt × $2.75/SqFt/yr = $8,800/yr ($733.33/mo)</li>
        <li><strong>Property Insurance:</strong> 3,200 SqFt × $1.10/SqFt/yr = $3,520/yr ($293.33/mo)</li>
        <li><strong>Total NNN Occupancy Cost:</strong> $36.35/SqFt/yr = $116,320/yr (<strong>$9,693.33/mo</strong>)</li>
      </ul>
      <h3>Related Commercial Documents</h3>
      <div class="pm-chip-grid">
        <a class="pm-chip" href="/templates/commercial-nnn-lease">Commercial NNN Lease PDF</a>
        <a class="pm-chip" href="/templates/commercial-lease">Commercial Lease Abstract</a>
        <a class="pm-chip" href="/templates/letter-of-intent-cre">Commercial Real Estate LOI</a>
        <a class="pm-chip" href="/templates/tenant-estoppel">Tenant Estoppel Certificate</a>
      </div>
    </article>"#
        .to_string()
}

fn render_nda_guide() -> String {
    r#"<section class="pm-hero">
      <span class="pm-eyebrow">Contracts &amp; Confidentiality</span>
      <h1>Non-Disclosure Agreement (NDA) Template: Mutual &amp; One-Way Clauses</h1>
      <p class="pm-lead">Use a mutual NDA when both parties exchange private product, pricing, or technical records, and a one-way NDA when only one side discloses proprietary information.</p>
      <div class="pm-cta-row">
        <a href="/templates/nda" class="pm-btn pm-btn-primary">Open NDA PDF Generator</a>
        <a href="/templates/nda?studio=1" class="pm-btn pm-btn-secondary">Edit in Pressmark Studio</a>
      </div>
    </section>
    <article class="pm-card" style="margin-bottom:24px;">
      <h2>Five Sections Every NDA Needs</h2>
      <p><strong>1. Parties and effective date:</strong> Identify each legal entity or individual by full registered name and address.</p>
      <p><strong>2. Definition of confidential information:</strong> Specify technical designs, source files, customer lists, financial records, and pricing terms covered by the agreement.</p>
      <p><strong>3. Standard exclusions:</strong> Exclude information that becomes public without breach, was already known before disclosure, or is independently developed without reference to the confidential material.</p>
      <p><strong>4. Permitted use and term:</strong> State the business evaluation or contractor engagement purpose and the confidentiality survival period (often 2 to 5 years).</p>
      <p><strong>5. Governing law and signature block:</strong> Name the state law that governs disputes and collect dated signatures from authorized representatives.</p>
      <h3>Related Contract Templates</h3>
      <div class="pm-chip-grid">
        <a class="pm-chip" href="/templates/nda">Non-Disclosure Agreement (NDA)</a>
        <a class="pm-chip" href="/templates/contractor-agreement">Independent Contractor Agreement</a>
        <a class="pm-chip" href="/templates/agreement-sow">Statement of Work (SOW)</a>
        <a class="pm-chip" href="/templates/agreement">Master Services Agreement</a>
      </div>
    </article>"#
        .to_string()
}

fn render_api_guide() -> String {
    r#"<section class="pm-hero">
      <span class="pm-eyebrow">REST API &amp; MCP Automation</span>
      <h1>PDF Invoice API, Stripe QR Payment Links &amp; MCP Automation</h1>
      <p class="pm-lead">Compile print-ready vector PDFs in milliseconds from a single JSON request or connect AI coding assistants to Pressmark over Streamable HTTP MCP with zero API keys required for guest calls.</p>
      <div class="pm-cta-row">
        <a href="/docs" class="pm-btn pm-btn-primary">Read Full API &amp; MCP Docs</a>
        <a href="/templates/invoice" class="pm-btn pm-btn-secondary">Try Invoice Template</a>
      </div>
    </section>
    <article class="pm-card" style="margin-bottom:24px;">
      <h2>Generate an Invoice PDF with a Stripe Payment QR Code</h2>
      <p>Pass <code>payment_link</code> and <code>payment_qr_code: true</code> in the request body to render a scannable vector QR block directly on the invoice PDF.</p>
      <pre><code>xh POST https://pressmark.dev/api/v1/generate?format=pdf \
  doc_type=invoice \
  doc_number=INV-2026-104 \
  from:='{"name":"Northstar Electrical LLC"}' \
  to:='{"name":"Summit Property Group"}' \
  payment_link="https://buy.stripe.com/example" \
  payment_qr_code:=true \
  items:='[{"description":"Panel upgrade","quantity":1,"unit_price":1450}]' \
  &gt; invoice.pdf</code></pre>
      <h3>Convert Estimates to Invoices and Paid Receipts</h3>
      <p>Use <code>POST /api/v1/lifecycle/convert</code> and <code>POST /api/v1/lifecycle/pay</code>—or the matching MCP tools <code>convert_document</code> and <code>record_payment</code>—to advance an estimate into an invoice, apply partial payments, or issue a paid receipt.</p>
      <div class="pm-chip-grid">
        <a class="pm-chip" href="/templates/invoice">Tax Invoice Generator</a>
        <a class="pm-chip" href="/templates/invoice-freelance">Freelance Invoice</a>
        <a class="pm-chip" href="/calculators/late-fee-invoice">Late Fee &amp; Tax Calculator</a>
        <a class="pm-chip" href="/pricing">Pricing &amp; API Plans</a>
      </div>
    </article>"#
        .to_string()
}
