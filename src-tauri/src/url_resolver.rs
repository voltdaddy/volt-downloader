//! Turning whatever the user pasted into a URL we can hand to yt-dlp.

pub fn detect(url: &str) -> &'static str {
    let u = url.to_lowercase();
    if u.contains("youtube.com") || u.contains("youtu.be") {
        "youtube"
    } else if u.contains("facebook.com") || u.contains("fb.watch") || u.contains("fb.com") {
        "facebook"
    } else {
        "unknown"
    }
}

pub fn normalize(input: &str) -> String {
    let s = input.trim();
    if s.is_empty() {
        return String::new();
    }
    let s = s.trim_matches(|c| c == '"' || c == '\'');

    // Share sheets and chat apps hand you a whole sentence ("look at this
    // https://…"), sometimes with a trailing quote or bracket. Keep the link.
    if let Some(start) = s.find("http://").or_else(|| s.find("https://")) {
        let tail = &s[start..];
        let end = tail
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == '>' || c == ')' || c == ']')
            .unwrap_or(tail.len());
        return tail[..end].to_string();
    }

    if s.starts_with("//") {
        return format!("https:{}", s);
    }
    format!("https://{}", s.trim_start_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_platforms() {
        assert_eq!(detect("https://www.youtube.com/watch?v=abc"), "youtube");
        assert_eq!(detect("https://youtu.be/abc"), "youtube");
        assert_eq!(detect("https://www.facebook.com/reel/123"), "facebook");
        assert_eq!(detect("https://fb.watch/x/"), "facebook");
        assert_eq!(detect("https://vimeo.com/1"), "unknown");
    }

    #[test]
    fn normalizes_input() {
        assert_eq!(normalize("  youtu.be/abc  "), "https://youtu.be/abc");
        assert_eq!(
            normalize("https://youtu.be/abc"),
            "https://youtu.be/abc"
        );
        assert_eq!(normalize("\"https://x.com/a\""), "https://x.com/a");
        // share-sheet text: the link is somewhere in the sentence
        assert_eq!(
            normalize("check this out https://youtu.be/abc?si=xyz lol"),
            "https://youtu.be/abc?si=xyz"
        );
        assert_eq!(
            normalize("Look (https://fb.watch/abc/)"),
            "https://fb.watch/abc/"
        );
        assert_eq!(normalize("//youtu.be/abc"), "https://youtu.be/abc");
    }
}
