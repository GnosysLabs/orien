//! Articles: Orien's own posts, on orien.network/articles/ and in the
//! wallet. The founder writes them on X; on the dashboard he pastes the
//! article's link, the server reads it (X serves the whole article to
//! anyone, signed in or not), and turns it into Markdown with the pictures
//! saved here, never linked to X. He fixes anything the import missed, then
//! posts it. Pages and the app get the article as HTML made from that
//! Markdown, with nothing from X's page passed through as it was.

use anyhow::{Context, Result, bail};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::api::{App, Failure};
use crate::store::Store;
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::json;
use std::sync::Arc;

/// The longest title, summary and body, in characters.
pub const MAX_TITLE: usize = 200;
pub const MAX_SUMMARY: usize = 240;
pub const MAX_BODY: usize = 100_000;
/// How much of X's page is read.
const PAGE_BYTES: usize = 3 << 20;
/// The biggest picture fetched from X.
const PICTURE_BYTES: usize = 20 << 20;
/// Pictures one import fetches, at most.
const MAX_PICTURES: usize = 40;

/// An article as written: what the dashboard sends and gets back.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Draft {
    pub title: String,
    /// The cover picture's name under /api/market/images/.
    #[serde(default)]
    pub cover: Option<String>,
    /// The words, in Markdown; pictures are `![caption](/api/market/images/NAME)`.
    pub body: String,
    /// The article on X, shown as "Also on X".
    #[serde(default)]
    pub x_url: Option<String>,
}

/// A posted article.
#[derive(Clone, Debug, Serialize)]
pub struct Article {
    pub id: i64,
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub cover: Option<String>,
    pub body: String,
    pub x_url: Option<String>,
    pub published: u64,
    pub updated: u64,
}

impl Draft {
    /// Trims the draft and says what's wrong with it, if anything.
    pub fn checked(mut self) -> Result<Draft, String> {
        self.title = self.title.trim().to_string();
        self.body = self.body.trim().to_string();
        if self.title.is_empty() {
            return Err("the article needs a title".into());
        }
        if self.title.chars().count() > MAX_TITLE {
            return Err(format!("the title can be at most {MAX_TITLE} characters"));
        }
        if self.body.is_empty() {
            return Err("the article has no words yet".into());
        }
        if self.body.chars().count() > MAX_BODY {
            return Err(format!("the article can be at most {MAX_BODY} characters"));
        }
        // Every article has a banner: on each card and atop the reader.
        match self.cover.as_deref() {
            None => return Err("the article needs a cover picture".into()),
            Some(c) if !picture_name(c) => return Err("that cover isn't one of our pictures".into()),
            _ => {}
        }
        self.x_url = self.x_url.map(|u| u.trim().to_string()).filter(|u| !u.is_empty());
        if let Some(link) = &self.x_url {
            if x_article(link).is_none() {
                return Err("the X link should look like https://x.com/OrienNetwork/status/…".into());
            }
        }
        Ok(self)
    }
}

/// Whether `name` is one of the server's picture names.
fn picture_name(name: &str) -> bool {
    name.len() == 36 && name.ends_with(".jpg") && name[..32].bytes().all(|b| b.is_ascii_hexdigit())
}

/// The pictures an article uses: its cover and those in its words.
pub fn pictures(draft: &Draft) -> Vec<String> {
    let mut names: Vec<String> = draft.cover.iter().cloned().collect();
    let mut rest = draft.body.as_str();
    while let Some(at) = rest.find("/api/market/images/") {
        rest = &rest[at + "/api/market/images/".len()..];
        let name: String = rest.chars().take(36).collect();
        if picture_name(&name) && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// An X article's link, made plain (https://x.com/NAME/article/ID), if
/// `link` is one.
pub fn x_article(link: &str) -> Option<String> {
    let url = url::Url::parse(link.trim()).ok()?;
    let host = url.host_str()?.trim_start_matches("www.").trim_start_matches("mobile.");
    if !(host == "x.com" || host == "twitter.com") {
        return None;
    }
    let parts: Vec<&str> = url.path_segments()?.filter(|p| !p.is_empty()).collect();
    match parts.as_slice() {
        // The article's own address, or the post X shares it as (the
        // same number: x.com/NAME/status/ID is x.com/NAME/article/ID).
        [name, "article" | "status", id, ..] if id.bytes().all(|b| b.is_ascii_digit()) && !id.is_empty() => Some(format!("https://x.com/{name}/article/{id}")),
        // An article's own address, without the account's name.
        ["i", "article", id, ..] if id.bytes().all(|b| b.is_ascii_digit()) && !id.is_empty() => Some(format!("https://x.com/i/article/{id}")),
        _ => None,
    }
}

/// A title as an address: "Every machine, in one place" becomes
/// "every-machine-in-one-place".
pub fn slug(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= 80 {
            break;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() { "article".into() } else { out }
}

/// The article's first words, as plain text, for lists and link cards.
pub fn summary(markdown: &str) -> String {
    use pulldown_cmark::{Event, Parser, Tag, TagEnd};
    let mut text = String::new();
    let mut in_paragraph = false;
    for event in Parser::new(markdown) {
        match event {
            Event::Start(Tag::Paragraph) => in_paragraph = true,
            Event::End(TagEnd::Paragraph) if in_paragraph && !text.trim().is_empty() => break,
            Event::End(TagEnd::Paragraph) => in_paragraph = false,
            Event::Start(Tag::Image { .. }) => in_paragraph = false,
            Event::Text(t) | Event::Code(t) if in_paragraph => text.push_str(&t),
            Event::SoftBreak | Event::HardBreak if in_paragraph => text.push(' '),
            _ => {}
        }
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= MAX_SUMMARY {
        return text;
    }
    let cut: String = text.chars().take(MAX_SUMMARY - 1).collect();
    format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head))
}

/// The article's words as HTML for the pages and the app: headings,
/// paragraphs, bold, italics, code, links, lists, quotes and pictures with
/// their captions. Anything written as HTML shows as text; links go only to
/// http and https; our pictures get the full address on `origin`.
pub fn html(markdown: &str, origin: &str) -> String {
    use pulldown_cmark::{CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
    let whole = |link: &str| -> Option<String> {
        if link.starts_with("/api/market/images/") {
            return Some(format!("{origin}{link}"));
        }
        let url = url::Url::parse(link).ok()?;
        matches!(url.scheme(), "http" | "https").then(|| url.to_string())
    };
    let mut events = Vec::new();
    let mut parser = Parser::new_ext(markdown, Options::ENABLE_STRIKETHROUGH).peekable();
    while let Some(event) = parser.next() {
        match event {
            // Written HTML is shown as the text it is.
            Event::Html(text) | Event::InlineHtml(text) => events.push(Event::Text(text)),
            // Headings: the page's title is its only h1.
            Event::Start(Tag::Heading { level, .. }) => {
                let level = if level <= HeadingLevel::H2 { HeadingLevel::H2 } else { HeadingLevel::H3 };
                events.push(Event::Start(Tag::Heading { level, id: None, classes: vec![], attrs: vec![] }));
            }
            Event::End(TagEnd::Heading(level)) => {
                events.push(Event::End(TagEnd::Heading(if level <= HeadingLevel::H2 { HeadingLevel::H2 } else { HeadingLevel::H3 })))
            }
            Event::Start(Tag::Link { link_type, dest_url, title, id }) => match whole(&dest_url) {
                Some(dest) => events.push(Event::Start(Tag::Link { link_type, dest_url: CowStr::from(dest), title, id })),
                None => {
                    // Not a link we pass on: its words alone.
                    let mut depth = 1;
                    for inner in parser.by_ref() {
                        match inner {
                            Event::Start(Tag::Link { .. }) => depth += 1,
                            Event::End(TagEnd::Link) => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            Event::Text(t) | Event::Code(t) => events.push(Event::Text(t)),
                            _ => {}
                        }
                    }
                }
            },
            // A picture: a figure with its caption (the picture's alt words).
            Event::Start(Tag::Image { dest_url, .. }) => {
                let mut caption = String::new();
                for inner in parser.by_ref() {
                    match inner {
                        Event::End(TagEnd::Image) => break,
                        Event::Text(t) | Event::Code(t) => caption.push_str(&t),
                        _ => {}
                    }
                }
                if let Some(src) = whole(&dest_url) {
                    let caption = escape(caption.trim());
                    let figcaption = if caption.is_empty() { String::new() } else { format!("<figcaption>{caption}</figcaption>") };
                    events.push(Event::Html(CowStr::from(format!(
                        "<figure><img src=\"{}\" alt=\"{caption}\" loading=\"lazy\">{figcaption}</figure>",
                        escape(&src)
                    ))));
                }
            }
            other => events.push(other),
        }
    }
    let mut out = String::new();
    pulldown_cmark::html::push_html(&mut out, events.into_iter());
    // A picture alone in a paragraph: the figure stands by itself.
    out.replace("<p><figure>", "<figure>").replace("</figure></p>", "</figure>")
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

// ---- For the pages and the app ----

/// The public routes: the list and each article. Any website or app may
/// read them.
pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/market/articles", get(list))
        .route("/api/market/articles/sitemap.xml", get(sitemap))
        .route("/api/market/articles/{slug}", get(one))
}

fn picture_url(origin: &str, name: &Option<String>) -> Option<String> {
    name.as_ref().map(|n| format!("{origin}/api/market/images/{n}"))
}

/// An article in a list: no words, just what a card shows. The cover is its
/// full address, https://orien.network/api/market/images/NAME (the app
/// loads pictures only in that form).
pub fn card(origin: &str, article: &Article) -> serde_json::Value {
    json!({
        "id": article.id,
        "slug": article.slug,
        "title": article.title,
        "summary": article.summary,
        "cover": picture_url(origin, &article.cover),
        "published": article.published,
        "x_url": article.x_url,
    })
}

/// An article whole, for its page and the app's reader: the words as
/// blocks (the app) and as HTML (the website).
pub fn whole(origin: &str, article: &Article) -> serde_json::Value {
    let mut out = card(origin, article);
    out["updated"] = json!(article.updated);
    out["url"] = json!(format!("{origin}/articles/{}/", article.slug));
    out["blocks"] = json!(blocks(&article.body));
    out["html"] = json!(html(&article.body, origin));
    out["markdown"] = json!(article.body);
    out
}

/// The words as plain blocks for the app: headings, paragraphs (runs of
/// text, each bold, italic, code or a link), pictures with captions,
/// quotes, lists, code and dividers. No HTML; links only http and https;
/// pictures only ours, by name.
pub fn blocks(markdown: &str) -> Vec<serde_json::Value> {
    use pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd};
    #[derive(Default, Clone)]
    struct Marks {
        bold: u32,
        italic: u32,
        link: Option<String>,
    }
    let mut out = Vec::new();
    let mut spans: Vec<serde_json::Value> = Vec::new();
    let mut marks = Marks::default();
    let mut heading: Option<u8> = None;
    let mut quote = 0u32;
    let mut lists: Vec<(bool, Vec<Vec<serde_json::Value>>)> = Vec::new();
    let mut code: Option<String> = None;
    let mut image: Option<(String, String)> = None;
    let push_span = |spans: &mut Vec<serde_json::Value>, text: &str, marks: &Marks, code: bool| {
        if text.is_empty() {
            return;
        }
        spans.push(json!({ "text": text, "bold": marks.bold > 0, "italic": marks.italic > 0, "code": code, "link": marks.link }));
    };
    let mut parser = Parser::new(markdown);
    while let Some(event) = parser.next() {
        if let Some(text) = code.as_mut() {
            match event {
                Event::Text(t) => text.push_str(&t),
                Event::End(TagEnd::CodeBlock) => {
                    out.push(json!({ "type": "code", "text": code.take().unwrap_or_default().trim_end() }));
                }
                _ => {}
            }
            continue;
        }
        if let Some((_, caption)) = image.as_mut() {
            match event {
                Event::Text(t) | Event::Code(t) => caption.push_str(&t),
                Event::End(TagEnd::Image) => {
                    let (src, caption) = image.take().unwrap_or_default();
                    let name = src.strip_prefix("/api/market/images/").filter(|n| picture_name(n));
                    if let Some(name) = name {
                        // A picture stands alone, even in the middle of a paragraph.
                        if !spans.is_empty() && lists.is_empty() {
                            out.push(json!({ "type": if quote > 0 { "quote" } else { "paragraph" }, "spans": std::mem::take(&mut spans) }));
                        }
                        out.push(json!({ "type": "image", "image": name, "caption": caption.trim() }));
                    }
                }
                _ => {}
            }
            continue;
        }
        match event {
            Event::Start(Tag::Heading { level, .. }) => heading = Some(if level <= HeadingLevel::H2 { 2 } else { 3 }),
            Event::End(TagEnd::Heading(_)) => {
                let text: String = spans.drain(..).filter_map(|s| s["text"].as_str().map(str::to_string)).collect();
                if !text.trim().is_empty() {
                    out.push(json!({ "type": "heading", "level": heading.unwrap_or(2), "text": text.trim() }));
                }
                heading = None;
            }
            Event::Start(Tag::BlockQuote(_)) => quote += 1,
            Event::End(TagEnd::BlockQuote(_)) => quote = quote.saturating_sub(1),
            Event::End(TagEnd::Paragraph) => {
                if !spans.is_empty() && lists.is_empty() {
                    out.push(json!({ "type": if quote > 0 { "quote" } else { "paragraph" }, "spans": std::mem::take(&mut spans) }));
                }
            }
            Event::Start(Tag::List(first)) => lists.push((first.is_some(), Vec::new())),
            Event::End(TagEnd::Item) => {
                if let Some((_, items)) = lists.last_mut() {
                    items.push(std::mem::take(&mut spans));
                }
            }
            Event::End(TagEnd::List(_)) => {
                if let Some((ordered, items)) = lists.pop() {
                    match lists.last_mut() {
                        // A list inside a list: its items join the outer one's.
                        Some((_, outer)) => outer.extend(items),
                        None => out.push(json!({ "type": "list", "ordered": ordered, "items": items })),
                    }
                }
            }
            Event::Start(Tag::CodeBlock(_)) => code = Some(String::new()),
            Event::Start(Tag::Image { dest_url, .. }) => image = Some((dest_url.to_string(), String::new())),
            Event::Start(Tag::Strong) => marks.bold += 1,
            Event::End(TagEnd::Strong) => marks.bold = marks.bold.saturating_sub(1),
            Event::Start(Tag::Emphasis) => marks.italic += 1,
            Event::End(TagEnd::Emphasis) => marks.italic = marks.italic.saturating_sub(1),
            Event::Start(Tag::Link { dest_url, .. }) => {
                marks.link = url::Url::parse(&dest_url).ok().filter(|u| matches!(u.scheme(), "http" | "https")).map(|u| u.to_string())
            }
            Event::End(TagEnd::Link) => marks.link = None,
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => push_span(&mut spans, &t, &marks, false),
            Event::Code(t) => push_span(&mut spans, &t, &marks, true),
            Event::SoftBreak => push_span(&mut spans, " ", &marks, false),
            Event::HardBreak => push_span(&mut spans, "\n", &marks, false),
            Event::Rule => out.push(json!({ "type": "divider" })),
            _ => {}
        }
    }
    out
}

const OPEN: [(header::HeaderName, &str); 2] = [(header::CACHE_CONTROL, "public, max-age=60"), (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")];

async fn list(State(app): State<Arc<App>>) -> Result<axum::response::Response, Failure> {
    let articles = app.store().articles()?;
    let newest = articles.iter().map(|a| a.published).max().unwrap_or(0);
    let cards: Vec<_> = articles.iter().take(50).map(|a| card(app.origin(), a)).collect();
    Ok((OPEN, Json(json!({ "articles": cards, "newest": newest }))).into_response())
}

async fn one(State(app): State<Arc<App>>, Path(slug): Path<String>) -> Result<axum::response::Response, Failure> {
    let article = app.store().article(&slug)?.ok_or(Failure::NotFound)?;
    Ok((OPEN, Json(whole(app.origin(), &article))).into_response())
}

/// The articles' pages, for search engines (robots.txt names this).
async fn sitemap(State(app): State<Arc<App>>) -> Result<axum::response::Response, Failure> {
    let articles = app.store().articles()?;
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");
    xml.push_str(&format!("<url><loc>{}/articles/</loc></url>\n", app.origin()));
    for a in &articles {
        xml.push_str(&format!(
            "<url><loc>{}/articles/{}/</loc><lastmod>{}</lastmod></url>\n",
            app.origin(),
            escape(&a.slug),
            crate::admin::date(a.updated / 86_400)
        ));
    }
    xml.push_str("</urlset>\n");
    Ok(([(header::CONTENT_TYPE, "application/xml"), (header::CACHE_CONTROL, "public, max-age=600")], xml).into_response())
}

// ---- Reading an X article ----

/// What the import found: the title, the cover's and the pictures'
/// addresses on X, and the words in Markdown (pictures still at X).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Imported {
    pub title: String,
    pub cover: Option<String>,
    pub body: String,
}

/// Fetches an X article and saves its pictures here: the draft to show in
/// the editor. Pictures that can't be fetched are left out, and said.
pub fn import(link: &str, folder: &crate::images::Folder) -> Result<(Draft, Vec<String>)> {
    let x_url = x_article(link).context("that isn't a link to an X post or article (https://x.com/NAME/status/… or …/article/…)")?;
    let page = crate::links::fetch_html(&x_url, PAGE_BYTES).context("X didn't answer; try again in a moment")?;
    let imported = read_x(&page)?;
    let mut problems = Vec::new();
    let mut save = |src: &str| -> Option<String> {
        let saved = crate::links::fetch_picture(src, PICTURE_BYTES)
            .and_then(|bytes| crate::images::post_picture(&bytes))
            .and_then(|(jpeg, _, _)| folder.save(&jpeg));
        match saved {
            Ok(name) => Some(name),
            Err(error) => {
                problems.push(format!("a picture couldn't be saved ({error}); add it again in the editor"));
                None
            }
        }
    };
    let cover = imported.cover.as_deref().and_then(&mut save);
    // Each picture in the words, fetched once.
    let mut body = imported.body;
    let mut fetched = 0;
    let mut at = 0;
    while let Some(found) = body[at..].find("](https://pbs.twimg.com/") {
        let open = at + found + 2;
        let close = body[open..].find(')').map_or(body.len(), |n| open + n);
        let src = body[open..close].to_string();
        let replacement = if fetched < MAX_PICTURES { save(&src).map(|name| format!("/api/market/images/{name}")) } else { None };
        fetched += 1;
        match replacement {
            Some(local) => {
                body.replace_range(open..close, &local);
                at = open + local.len();
            }
            None => {
                // The picture is dropped, with its caption kept as words.
                let start = body[..open].rfind("![").unwrap_or(open - 2);
                let caption = body[start + 2..open - 2].to_string();
                body.replace_range(start..close + 1, &caption);
                at = start + caption.len();
            }
        }
    }
    let draft = Draft { title: cut(&imported.title, MAX_TITLE), cover, body, x_url: Some(x_url) };
    Ok((draft, problems))
}

fn cut(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

/// Reads an article from X's page for it.
pub fn read_x(page: &str) -> Result<Imported> {
    let marker = page.find("data-article-body-html").context(
        "X's page didn't have an article in it: if the link is to an ordinary post rather than an article, there's nothing to import. Otherwise X may have changed its pages; write or paste the article in the editor instead",
    )?;
    let start = page[..marker].rfind('<').context("X's page is not as expected")?;
    let tokens = tokenize(&page[start..]);
    // The body: from its opening div to the one that closes it.
    let mut depth = 0;
    let mut end = tokens.len();
    for (at, token) in tokens.iter().enumerate() {
        match token {
            Token::Open(name, _) if name == "div" => depth += 1,
            Token::Close(name) if name == "div" => {
                depth -= 1;
                if depth == 0 {
                    end = at;
                    break;
                }
            }
            _ => {}
        }
    }
    let mut body = markdown(&tokens[1.min(end)..end]);

    let title = title(page).unwrap_or_default();
    // X repeats the title as the first heading.
    if !title.is_empty() {
        for heading in ["# ", "## ", "### "] {
            let repeated = format!("{heading}{}", md_escape(&title));
            if let Some(rest) = body.strip_prefix(&repeated) {
                body = rest.trim_start().to_string();
            }
        }
    }
    if body.trim().is_empty() {
        bail!("the article on X came through empty. X may have changed its pages; write or paste the article below instead");
    }
    let cover = cover(page);
    Ok(Imported { title, cover, body })
}

/// The article's title: the page's title up to " | " (X adds " | NAME (@handle) on X").
fn title(page: &str) -> Option<String> {
    let at = page.find("<title")?;
    let open = page[at..].find('>')? + at + 1;
    let close = page[open..].find("</title")? + open;
    let whole = decode(&page[open..close]);
    let title = whole.rsplit_once(" | ").map_or(whole.as_str(), |(t, _)| t).trim().to_string();
    (!title.is_empty() && title != "X").then_some(title)
}

/// The cover picture's address: X marks it "Article cover image".
fn cover(page: &str) -> Option<String> {
    for token in tokenize(page) {
        if let Token::Open(name, attrs) = token {
            if name == "img" && attr(&attrs, "alt").is_some_and(|a| a.eq_ignore_ascii_case("Article cover image")) {
                return attr(&attrs, "src").map(|s| larger(&s));
            }
        }
    }
    None
}

/// A picture on X at its large size.
pub fn larger(src: &str) -> String {
    match url::Url::parse(src) {
        Ok(mut url) if url.host_str() == Some("pbs.twimg.com") && url.path().starts_with("/media/") => {
            let format = url.query_pairs().find(|(k, _)| k == "format").map(|(_, v)| v.to_string());
            let path = url.path().to_string();
            let (stem, ext) = path.rsplit_once('.').filter(|(_, e)| e.len() <= 4).map_or((path.as_str(), None), |(s, e)| (s, Some(e)));
            let format = format.or(ext.map(str::to_string)).unwrap_or_else(|| "jpg".into());
            url.set_path(stem);
            url.set_query(Some(&format!("format={format}&name=large")));
            url.to_string()
        }
        _ => src.to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Open(String, Vec<(String, String)>),
    Close(String),
    Text(String),
}

fn attr(attrs: &[(String, String)], name: &str) -> Option<String> {
    attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone())
}

const VOID: [&str; 8] = ["img", "br", "hr", "meta", "link", "input", "source", "wbr"];

/// A forgiving split of HTML into tags and text. Comments, scripts and
/// styles are skipped.
fn tokenize(html: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let bytes = html.as_bytes();
    let mut at = 0;
    while at < html.len() {
        if bytes[at] != b'<' {
            let next = html[at..].find('<').map_or(html.len(), |n| at + n);
            tokens.push(Token::Text(decode(&html[at..next])));
            at = next;
            continue;
        }
        if html[at..].starts_with("<!--") {
            at = html[at..].find("-->").map_or(html.len(), |n| at + n + 3);
            continue;
        }
        // The tag's end: the first '>' outside quotes.
        let mut quote = None;
        let mut end = None;
        for (i, b) in bytes[at + 1..].iter().enumerate() {
            match (quote, b) {
                (None, b'"' | b'\'') => quote = Some(*b),
                (Some(q), b) if *b == q => quote = None,
                (None, b'>') => {
                    end = Some(at + 1 + i);
                    break;
                }
                _ => {}
            }
        }
        let Some(end) = end else { break };
        let inside = &html[at + 1..end];
        at = end + 1;
        if let Some(name) = inside.strip_prefix('/') {
            tokens.push(Token::Close(name.trim().to_ascii_lowercase()));
            continue;
        }
        if inside.starts_with('!') || inside.starts_with('?') {
            continue;
        }
        let name_end = inside.find(|c: char| c.is_whitespace() || c == '/').unwrap_or(inside.len());
        let name = inside[..name_end].to_ascii_lowercase();
        let attrs = attributes(&inside[name_end..]);
        if name == "script" || name == "style" {
            at = html[at..].to_ascii_lowercase().find(&format!("</{name}")).map_or(html.len(), |n| at + n);
            continue;
        }
        let void = VOID.contains(&name.as_str()) || inside.ends_with('/');
        tokens.push(Token::Open(name.clone(), attrs));
        if void {
            tokens.push(Token::Close(name));
        }
    }
    tokens
}

fn attributes(text: &str) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let mut rest = text.trim_start_matches('/').trim();
    while !rest.is_empty() {
        let name_end = rest.find(|c: char| c.is_whitespace() || c == '=' || c == '/').unwrap_or(rest.len());
        let name = rest[..name_end].to_ascii_lowercase();
        rest = rest[name_end..].trim_start();
        let mut value = String::new();
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            if let Some(q) = after.chars().next().filter(|c| *c == '"' || *c == '\'') {
                let close = after[1..].find(q).map_or(after.len(), |n| n + 1);
                value = decode(&after[1..close.min(after.len())]);
                rest = after.get(close + 1..).unwrap_or("");
            } else {
                let v_end = after.find(char::is_whitespace).unwrap_or(after.len());
                value = decode(&after[..v_end]);
                rest = &after[v_end..];
            }
        }
        rest = rest.trim_start_matches('/').trim_start();
        if !name.is_empty() {
            attrs.push((name, value));
        }
    }
    attrs
}

/// HTML's character references, the common ones and numbered ones.
fn decode(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(semi) = rest[..rest.len().min(12)].find(';') else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..semi];
        let ch = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "mdash" => Some('—'),
            "ndash" => Some('–'),
            "hellip" => Some('…'),
            "rsquo" => Some('’'),
            "lsquo" => Some('‘'),
            "rdquo" => Some('”'),
            "ldquo" => Some('“'),
            _ if name.starts_with("#x") || name.starts_with("#X") => u32::from_str_radix(&name[2..], 16).ok().and_then(char::from_u32),
            _ if name.starts_with('#') => name[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Text made safe to stand in Markdown as itself.
fn md_escape(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, &c) in chars.iter().enumerate() {
        // An underscore inside a word (YOUR_ADDRESS) is never a mark.
        let inside_word = c == '_'
            && i > 0
            && chars.get(i + 1).is_some_and(|n| n.is_alphanumeric())
            && chars[i - 1].is_alphanumeric();
        if matches!(c, '\\' | '*' | '_' | '`' | '[' | ']' | '<' | '>' | '#' | '|' | '~') && !inside_word {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// X's article HTML as Markdown.
fn markdown(tokens: &[Token]) -> String {
    let mut blocks: Vec<String> = Vec::new();
    let mut line = String::new();
    // The open blocks and inline marks, innermost last.
    let mut lists: Vec<(bool, usize)> = Vec::new();
    let mut quote = false;
    let mut pre: Option<String> = None;
    let mut heading: Option<&str> = None;
    let mut link: Option<(String, usize)> = None;
    let mut figure: Option<(Option<String>, String)> = None;
    let mut in_caption = false;
    let mut code = false;

    let flush = |line: &mut String, blocks: &mut Vec<String>, quote: bool, heading: Option<&str>, lists: &[(bool, usize)]| {
        let text = line.trim().to_string();
        line.clear();
        if text.is_empty() {
            return;
        }
        let mut block = match (heading, lists.last()) {
            (Some(mark), _) => format!("{mark} {}", text.replace('\n', " ")),
            (None, Some((ordered, n))) => {
                let indent = "   ".repeat(lists.len() - 1);
                let mark = if *ordered { format!("{n}.") } else { "-".into() };
                format!("{indent}{mark} {}", text.replace('\n', "  \n  "))
            }
            (None, None) => text.replace('\n', "  \n"),
        };
        if quote {
            block = block.lines().map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n");
        }
        blocks.push(block);
    };

    for token in tokens {
        if let Some(text) = pre.as_mut() {
            match token {
                Token::Text(t) => text.push_str(t),
                Token::Open(name, _) if name == "br" => text.push('\n'),
                Token::Close(name) if name == "pre" => {
                    let body = pre.take().unwrap_or_default();
                    let body = body.trim_matches('\n');
                    if !body.trim().is_empty() {
                        let fence = if body.contains("```") { "~~~~" } else { "```" };
                        blocks.push(format!("{fence}\n{body}\n{fence}"));
                    }
                }
                _ => {}
            }
            continue;
        }
        if let Some((src, caption)) = figure.as_mut() {
            match token {
                Token::Open(name, attrs) if name == "img" && src.is_none() => *src = attr(attrs, "src").map(|s| larger(&s)),
                Token::Open(name, _) if name == "figcaption" => in_caption = true,
                Token::Close(name) if name == "figcaption" => in_caption = false,
                Token::Text(t) if in_caption => caption.push_str(t),
                Token::Close(name) if name == "figure" => {
                    if let Some(src) = src.take() {
                        let caption = caption.split_whitespace().collect::<Vec<_>>().join(" ");
                        blocks.push(format!("![{}]({src})", md_escape(&caption)));
                    }
                    figure = None;
                    in_caption = false;
                }
                _ => {}
            }
            continue;
        }
        match token {
            Token::Text(t) => {
                if code {
                    line.push_str(&t.replace('`', "'"));
                } else {
                    line.push_str(&md_escape(t));
                }
            }
            Token::Open(name, attrs) => match name.as_str() {
                "p" | "div" => flush(&mut line, &mut blocks, quote, heading, &lists),
                "h1" | "h2" => {
                    flush(&mut line, &mut blocks, quote, heading, &lists);
                    heading = Some("##");
                }
                "h3" | "h4" | "h5" | "h6" => {
                    flush(&mut line, &mut blocks, quote, heading, &lists);
                    heading = Some("###");
                }
                "ul" | "ol" => {
                    flush(&mut line, &mut blocks, quote, heading, &lists);
                    lists.push((name == "ol", 0));
                }
                "li" => {
                    flush(&mut line, &mut blocks, quote, heading, &lists);
                    if let Some(list) = lists.last_mut() {
                        list.1 += 1;
                    }
                }
                "blockquote" => {
                    flush(&mut line, &mut blocks, quote, heading, &lists);
                    quote = true;
                }
                "pre" => {
                    flush(&mut line, &mut blocks, quote, heading, &lists);
                    pre = Some(String::new());
                }
                "figure" => {
                    flush(&mut line, &mut blocks, quote, heading, &lists);
                    figure = Some((None, String::new()));
                }
                "img" => {
                    if let Some(src) = attr(attrs, "src") {
                        flush(&mut line, &mut blocks, quote, heading, &lists);
                        blocks.push(format!("![]({})", larger(&src)));
                    }
                }
                "br" => line.push('\n'),
                "strong" | "b" if !code => line.push_str("**"),
                "em" | "i" if !code => line.push('*'),
                "s" | "del" if !code => line.push_str("~~"),
                "code" => {
                    line.push('`');
                    code = true;
                }
                "a" => {
                    let href = attr(attrs, "href").unwrap_or_default();
                    let href = if href.starts_with('/') { format!("https://x.com{href}") } else { href };
                    if href.starts_with("http") {
                        line.push('[');
                        link = Some((href, line.len()));
                    }
                }
                _ => {}
            },
            Token::Close(name) => match name.as_str() {
                "p" | "div" | "li" => flush(&mut line, &mut blocks, quote, heading, &lists),
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    flush(&mut line, &mut blocks, quote, heading, &lists);
                    heading = None;
                }
                "ul" | "ol" => {
                    flush(&mut line, &mut blocks, quote, heading, &lists);
                    lists.pop();
                }
                "blockquote" => {
                    flush(&mut line, &mut blocks, quote, heading, &lists);
                    quote = false;
                }
                "strong" | "b" if !code => line.push_str("**"),
                "em" | "i" if !code => line.push('*'),
                "s" | "del" if !code => line.push_str("~~"),
                "code" => {
                    line.push('`');
                    code = false;
                }
                "a" => {
                    if let Some((href, from)) = link.take() {
                        if line[from..].trim().is_empty() {
                            line.truncate(from - 1);
                        } else {
                            line.push_str(&format!("]({href})"));
                        }
                    }
                }
                _ => {}
            },
        }
    }
    flush(&mut line, &mut blocks, quote, heading, &lists);
    // Empty marks X sometimes leaves ("****").
    let blocks: Vec<String> = blocks.into_iter().map(|b| b.replace("****", "")).filter(|b| !b.trim().is_empty()).collect();
    // List items stay together; other blocks get a blank line between.
    let mut out = String::new();
    for (i, block) in blocks.iter().enumerate() {
        if i > 0 {
            let item = |b: &str| {
                let t = b.trim_start();
                t.starts_with("- ") || t.split_once(". ").is_some_and(|(n, _)| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
            };
            out.push_str(if item(&blocks[i - 1]) && item(block) { "\n" } else { "\n\n" });
        }
        out.push_str(block);
    }
    out
}

// ---- Kept on the server ----

impl Store {
    pub(crate) fn create_articles_table(&self) -> Result<()> {
        self.db.execute_batch(
            "CREATE TABLE IF NOT EXISTS articles (
                 id INTEGER PRIMARY KEY,
                 slug TEXT NOT NULL UNIQUE,
                 title TEXT NOT NULL,
                 summary TEXT NOT NULL,
                 cover TEXT,
                 body TEXT NOT NULL,
                 x_url TEXT,
                 published INTEGER NOT NULL,
                 updated INTEGER NOT NULL
             );",
        )?;
        Ok(())
    }

    fn article_from(row: &rusqlite::Row) -> rusqlite::Result<Article> {
        Ok(Article {
            id: row.get(0)?,
            slug: row.get(1)?,
            title: row.get(2)?,
            summary: row.get(3)?,
            cover: row.get(4)?,
            body: row.get(5)?,
            x_url: row.get(6)?,
            published: row.get::<_, i64>(7)? as u64,
            updated: row.get::<_, i64>(8)? as u64,
        })
    }

    /// Every article, newest first.
    pub fn articles(&self) -> Result<Vec<Article>> {
        let mut statement = self
            .db
            .prepare("SELECT id, slug, title, summary, cover, body, x_url, published, updated FROM articles ORDER BY published DESC, id DESC")?;
        let rows = statement.query_map([], Store::article_from)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn article(&self, slug: &str) -> Result<Option<Article>> {
        Ok(self
            .db
            .query_row(
                "SELECT id, slug, title, summary, cover, body, x_url, published, updated FROM articles WHERE slug = ?1",
                [slug],
                Store::article_from,
            )
            .optional()?)
    }

    pub fn article_by_id(&self, id: i64) -> Result<Option<Article>> {
        Ok(self
            .db
            .query_row(
                "SELECT id, slug, title, summary, cover, body, x_url, published, updated FROM articles WHERE id = ?1",
                [id],
                Store::article_from,
            )
            .optional()?)
    }

    /// Posts an article; gives it back with its address.
    pub fn post_article(&self, draft: &Draft, now: u64) -> Result<Article> {
        let base = slug(&draft.title);
        let mut slug = base.clone();
        let mut n = 2;
        while self.db.query_row("SELECT COUNT(*) FROM articles WHERE slug = ?1", [&slug], |r| r.get::<_, i64>(0))? > 0 {
            slug = format!("{base}-{n}");
            n += 1;
        }
        self.db.execute(
            "INSERT INTO articles (slug, title, summary, cover, body, x_url, published, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            params![slug, draft.title, summary(&draft.body), draft.cover, draft.body, draft.x_url, now as i64],
        )?;
        self.article_by_id(self.db.last_insert_rowid())?.context("the article was not kept")
    }

    /// Changes an article's words; its address and date stay. Gives the
    /// pictures it no longer uses.
    pub fn edit_article(&self, id: i64, draft: &Draft, now: u64) -> Result<Vec<String>> {
        let old = self.article_by_id(id)?.with_context(|| format!("there is no article {id}"))?;
        self.db.execute(
            "UPDATE articles SET title = ?2, summary = ?3, cover = ?4, body = ?5, x_url = ?6, updated = ?7 WHERE id = ?1",
            params![id, draft.title, summary(&draft.body), draft.cover, draft.body, draft.x_url, now as i64],
        )?;
        let kept = pictures(draft);
        let was = Draft { title: old.title, cover: old.cover, body: old.body, x_url: old.x_url };
        Ok(pictures(&was).into_iter().filter(|p| !kept.contains(p)).collect())
    }

    /// Takes an article down for good; gives its pictures, which can go.
    pub fn remove_article(&self, id: i64) -> Result<Vec<String>> {
        let old = self.article_by_id(id)?.with_context(|| format!("there is no article {id}"))?;
        self.db.execute("DELETE FROM articles WHERE id = ?1", [id])?;
        Ok(pictures(&Draft { title: old.title, cover: old.cover, body: old.body, x_url: old.x_url }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<html><head><title>Every machine you mine on, in one place | Orien ORN (@OrienNetwork) on X</title>
<style>.x-article-body{margin:0}</style></head><body>
<img alt="Article cover image" src="https://pbs.twimg.com/media/HYRIC-2agAEy-sP?format=jpg&amp;name=medium">
<div class="x-article-body"><div data-article-body-html=""><h3><span style="white-space: pre-wrap;">Every machine you mine on, in one place</span></h3>
<p><span>If you mine Orien on more than one computer, you&#x27;ve had to check each one.</span></p>
<p><span>Orien Wallet 1.9.43 brings them <strong>together</strong>, with <em>two</em> tabs and <code>orien mine</code>.</span></p>
<h3><span>This computer</span></h3>
<figure><div><a href="/OrienNetwork/article/1/media/2"><img alt="" src="https://pbs.twimg.com/media/HYRJ6y1aQAEQ2JB.jpg" width="2560" height="1553"></a></div><figcaption>This computer: mining on the machine you're using.</figcaption></figure>
<ul><li>One *star*</li><li>Two, see <a href="https://orien.network/advanced/">Advanced</a></li></ul>
<pre><code>orien mine YOUR_ADDRESS --pair YOUR_CODE</code></pre>
<blockquote><p>Quoted words</p></blockquote>
<div><div>nested</div></div></div></div><div>after the article</div></body></html>"#;

    #[test]
    fn an_x_article_becomes_markdown_with_its_title_cover_and_pictures() {
        let imported = read_x(PAGE).unwrap();
        assert_eq!(imported.title, "Every machine you mine on, in one place");
        assert_eq!(imported.cover.as_deref(), Some("https://pbs.twimg.com/media/HYRIC-2agAEy-sP?format=jpg&name=large"));
        assert_eq!(
            imported.body,
            "If you mine Orien on more than one computer, you've had to check each one.\n\n\
             Orien Wallet 1.9.43 brings them **together**, with *two* tabs and `orien mine`.\n\n\
             ### This computer\n\n\
             ![This computer: mining on the machine you're using.](https://pbs.twimg.com/media/HYRJ6y1aQAEQ2JB?format=jpg&name=large)\n\n\
             - One \\*star\\*\n\
             - Two, see [Advanced](https://orien.network/advanced/)\n\n\
             ```\norien mine YOUR_ADDRESS --pair YOUR_CODE\n```\n\n\
             > Quoted words\n\n\
             nested"
        );
    }

    #[test]
    fn a_page_without_the_article_fails_clearly() {
        let error = read_x("<html><title>X</title><body>Something went wrong</body></html>").unwrap_err().to_string();
        assert!(error.contains("X may have changed"), "{error}");
    }

    #[test]
    fn the_html_is_ours_alone() {
        let body = "## Big\n\n#### Small\n\nHi <script>alert(1)</script> [bad](javascript:alert(1)) [good](https://x.com/a)\n\n\
                    ![A *caption*](/api/market/images/0123456789abcdef0123456789abcdef.jpg)\n\n![x](javascript:1)";
        let html = html(body, "https://orien.network");
        assert!(html.contains("<h2>Big</h2>") && html.contains("<h3>Small</h3>"), "{html}");
        assert!(html.contains("&lt;script&gt;") && !html.contains("<script"), "{html}");
        assert!(!html.contains("javascript"), "{html}");
        assert!(html.contains(r#"<a href="https://x.com/a">good</a>"#), "{html}");
        assert!(
            html.contains(r#"<figure><img src="https://orien.network/api/market/images/0123456789abcdef0123456789abcdef.jpg" alt="A caption" loading="lazy"><figcaption>A caption</figcaption></figure>"#),
            "{html}"
        );
        assert!(!html.contains("<p><figure>"), "{html}");
    }

    #[test]
    fn the_app_gets_plain_blocks() {
        let body = "Intro with **bold**, *it*, `code` and [a link](https://orien.network/) and [bad](javascript:x).\n\n\
                    ### Head\n\n![Cap](/api/market/images/0123456789abcdef0123456789abcdef.jpg)\n\n![Not ours](https://evil.com/a.jpg)\n\n\
                    - one\n- two\n\n```\norien mine X\n```\n\n> quoted\n\n---";
        let got = blocks(body);
        let kinds: Vec<&str> = got.iter().map(|b| b["type"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["paragraph", "heading", "image", "list", "code", "quote", "divider"]);
        let spans = got[0]["spans"].as_array().unwrap();
        assert!(spans.iter().any(|s| s["text"] == "bold" && s["bold"] == true));
        assert!(spans.iter().any(|s| s["text"] == "code" && s["code"] == true));
        assert!(spans.iter().any(|s| s["text"] == "a link" && s["link"] == "https://orien.network/"));
        assert!(spans.iter().any(|s| s["text"] == "bad" && s["link"].is_null()));
        assert_eq!(got[1], json!({ "type": "heading", "level": 3, "text": "Head" }));
        assert_eq!(got[2], json!({ "type": "image", "image": "0123456789abcdef0123456789abcdef.jpg", "caption": "Cap" }));
        assert_eq!(got[3]["items"].as_array().unwrap().len(), 2);
        assert_eq!(got[4]["text"], "orien mine X");
    }

    #[test]
    fn links_slugs_summaries_and_pictures() {
        assert_eq!(x_article("https://x.com/OrienNetwork/article/2126905808344723483?s=20").as_deref(), Some("https://x.com/OrienNetwork/article/2126905808344723483"));
        assert_eq!(x_article("https://twitter.com/i/article/123").as_deref(), Some("https://x.com/i/article/123"));
        assert_eq!(x_article("https://x.com/OrienNetwork/status/2126905808344723483").as_deref(), Some("https://x.com/OrienNetwork/article/2126905808344723483"));
        assert_eq!(x_article("https://x.com/OrienNetwork/likes"), None);
        assert_eq!(x_article("https://evil.com/OrienNetwork/article/123"), None);
        assert_eq!(slug("Every machine you mine on, in one place!"), "every-machine-you-mine-on-in-one-place");
        assert_eq!(slug("???"), "article");
        assert_eq!(summary("![pic](/a.jpg)\n\nFirst **words** here.\n\nSecond."), "First words here.");
        let draft = Draft {
            title: "t".into(),
            cover: Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.jpg".into()),
            body: "![](/api/market/images/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.jpg) ![](/api/market/images/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.jpg)".into(),
            x_url: None,
        };
        assert_eq!(pictures(&draft), vec!["aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.jpg", "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.jpg"]);
    }
}
