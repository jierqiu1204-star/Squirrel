use crate::app::{App, Page};
use anyhow::Result;
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyEventKind},
    execute, queue,
    style::{Color, Print, ResetColor, SetForegroundColor},
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    io::{self, Write},
    time::Duration,
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

struct Terminal;
impl Drop for Terminal {
    fn drop(&mut self) {
        #[cfg(unix)]
        let _ = execute!(io::stdout(), crossterm::event::DisableBracketedPaste);
        let _ = execute!(io::stdout(), ResetColor, Show, LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
    }
}

fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}
fn clip(s: &str, w: usize) -> String {
    if w == 0 {
        return String::new();
    }
    if s.width() <= w {
        return s.to_owned();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in s.chars() {
        let n = c.width().unwrap_or(0);
        if used + n >= w {
            break;
        }
        used += n;
        out.push(c);
    }
    out.push('…');
    out
}
fn columns(left: &str, right: &str, width: usize, menu_column: Option<usize>) -> String {
    let left = clean(left);
    let right = clean(right);
    if right.is_empty() || width < 14 {
        return clip(&left, width);
    }
    let field = menu_column
        .unwrap_or_else(|| {
            width
                .saturating_sub(right.width() + 2)
                .max(left.width().min(width / 2))
        })
        .min(width - 3);
    let left = clip(&left, field);
    let gap = field - left.width() + 2;
    format!(
        "{left}{}{right}",
        " ".repeat(gap),
        right = clip(&right, width.saturating_sub(field + 2))
    )
}

const MARK: &[&str] = &[
    r"  ____              _                _ ",
    r" / ___|  __ _ _   _(_)_ __ _ __ ___| |",
    r" \___ \ / _' | | | | | '__| '__/ _ \ |",
    r"  ___) | (_| | |_| | | |  | | |  __/ |",
    r" |____/ \__, |\__,_|_|_|  |_|  \___|_|",
    r"           |_|",
];

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![];
    let mut line = String::new();
    let mut used = 0;
    for c in clean(text).chars() {
        let n = c.width().unwrap_or(0);
        if used + n > width && !line.is_empty() {
            lines.push(std::mem::take(&mut line));
            used = 0;
        }
        used += n;
        line.push(c);
    }
    lines.push(line);
    lines
}

fn shortcut_lines(footer: &str, width: usize) -> Vec<String> {
    let separator = "  |  ";
    let mut lines = Vec::new();
    let mut line = String::new();
    for key in footer.split(separator) {
        if !line.is_empty() {
            if line.width() + separator.len() + key.width() > width {
                lines.push(std::mem::take(&mut line));
            } else {
                line.push_str(separator);
            }
        }
        line.push_str(key);
    }
    lines.push(line);
    lines
}

fn draw(out: &mut impl Write, page: Page, (cols, rows): (u16, u16), colors: bool) -> Result<()> {
    let w = usize::from(cols.saturating_sub(2));
    let h = usize::from(rows);
    if w == 0 || h < 2 {
        return Ok(());
    }
    let mut frame = io::BufWriter::new(out);
    queue!(frame, MoveTo(0, 0), Clear(ClearType::All))?;
    let mut put = |x: usize, y: usize, text: &str, color: Color| -> Result<()> {
        if x < w && y < h {
            queue!(frame, MoveTo((x + 1) as u16, y as u16))?;
            if colors {
                queue!(frame, SetForegroundColor(color))?;
            }
            queue!(frame, Print(clip(&clean(text), w - x)), ResetColor)?;
        }
        Ok(())
    };
    let keys = shortcut_lines(page.footer, w);
    let has_note = usize::from(!page.note.is_empty());
    let issues = page.issue_summary.filter(|_| h >= keys.len() + 4);
    let issue_rows = usize::from(issues.is_some());
    let origins = page
        .origins
        .filter(|_| w >= 10 && h >= keys.len() + issue_rows + 5);
    let count_rows = usize::from(origins.is_some());
    let content_end =
        h.saturating_sub(keys.len() + has_note + count_rows + issue_rows + usize::from(h >= 10));
    let mut y = usize::from(content_end >= 12);
    let side = MARK.iter().map(|s| s.len()).max().unwrap_or(0) + 2;
    if page.home
        && side + page.title.width().max(page.subtitle.width()) <= w
        && y + MARK.len() + 1 + page.rows.len() <= content_end
    {
        for (i, word) in MARK.iter().enumerate() {
            put(0, y + i, word, Color::Green)?;
        }
        y += MARK.len();
        put(side, y - 2, &page.title, Color::Blue)?;
        put(side, y - 1, &page.subtitle, Color::Green)?;
    } else if y < content_end {
        put(
            0,
            y,
            &page.title,
            if page.home {
                Color::Blue
            } else {
                Color::Magenta
            },
        )?;
        y += 1;
        if let Some((selected, total)) = page.selection {
            let count = format!("{selected}/{total} selected");
            let x = page.title.width() + 2;
            if x + count.width() <= w {
                put(x, y - 1, &count, Color::DarkGrey)?;
            } else if y < content_end {
                put(0, y, &count, Color::DarkGrey)?;
                y += 1;
            }
        }
        if !page.subtitle.is_empty() && y + 1 < content_end {
            put(
                0,
                y,
                &page.subtitle,
                if page.home { Color::Green } else { Color::Grey },
            )?;
            y += 1;
        }
    }
    if h >= 10 && y + 1 < content_end {
        y += 1;
    }
    let menu_column = if page.selection.is_some() {
        Some((w / 2).saturating_sub(3))
    } else {
        page.home
            .then(|| page.rows.iter().map(|r| r.left.width()).max().unwrap_or(0))
    };
    let room = content_end.saturating_sub(y);
    let from = page.index.saturating_sub(room.saturating_sub(1));
    for (n, row) in page.rows.iter().enumerate().skip(from).take(room) {
        let selected = n == page.index;
        let arrow = if selected { "➤" } else { " " };
        let prefix = if page.numbered {
            format!("{arrow} {:>1}. ", n + 1)
        } else {
            format!("{arrow} ")
        };
        let width = w.saturating_sub(prefix.width());
        let lines = if page.wrap {
            wrap(&row.left, width)
        } else {
            vec![columns(&row.left, &row.right, width, menu_column)]
        };
        for (i, s) in lines.iter().enumerate() {
            if y >= content_end {
                break;
            }
            let prefix = if i == 0 {
                prefix.clone()
            } else {
                " ".repeat(prefix.width())
            };
            put(
                0,
                y,
                &format!("{prefix}{s}"),
                if selected { Color::Cyan } else { Color::White },
            )?;
            y += 1;
        }
    }
    if let Some(message) = page.empty_message
        && y < content_end
    {
        put(0, y, message, Color::DarkGrey)?;
    }
    let controls_y = if page.home {
        (y + 1).min(content_end)
    } else {
        content_end
    };
    let keys_y = controls_y
        + if page.home {
            0
        } else {
            count_rows + issue_rows + has_note
        };
    for (i, keys) in keys.iter().enumerate() {
        put(0, keys_y + i, keys, Color::DarkGrey)?;
    }
    let status_y = controls_y + if page.home { keys.len() } else { 0 };
    if let Some(progress) = origins {
        let checked = format!("{}/{}", progress.checked, progress.total);
        let full = format!("{checked} checked | {} found", progress.found);
        let short = format!("{checked} | {} found", progress.found);
        let text = [full.as_str(), short.as_str()]
            .into_iter()
            .find(|line| line.len() <= w)
            .unwrap_or(&checked);
        put(0, status_y, text, Color::Grey)?;
    }
    if let Some(summary) = issues {
        put(0, status_y + count_rows, &summary, Color::Yellow)?;
    }
    if has_note != 0 {
        put(
            0,
            status_y + count_rows + issue_rows,
            &page.note,
            Color::Yellow,
        )?;
    }
    frame.flush()?;
    Ok(())
}

pub fn run(mut app: App) -> Result<()> {
    terminal::enable_raw_mode()?;
    let _guard = Terminal;
    let mut out = io::stdout();
    execute!(out, EnterAlternateScreen, Hide)?;
    #[cfg(unix)]
    execute!(out, crossterm::event::EnableBracketedPaste)?;
    let colors = std::env::var_os("NO_COLOR").is_none();
    let mut redraw = true;
    while !app.quit {
        if app.drain() || redraw || app.animating() {
            draw(&mut out, app.page(), terminal::size()?, colors)?;
        }
        redraw = event::poll(Duration::from_millis(120))?;
        if redraw {
            match event::read()? {
                Event::Key(k) if k.kind != KeyEventKind::Release => {
                    if let Err(e) = app.key(k) {
                        app.note = format!("{e:#}");
                    }
                }
                Event::Paste(s) => app.paste(&s),
                _ => (),
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::OriginProgress;
    use crate::remote::Forge;

    #[test]
    fn origin_footer_shows_only_text_counts() -> Result<()> {
        let home = tempfile::tempdir()?;
        let app = App::open(home.path(), Forge::default())?;
        for (cols, expected) in [
            (80, "2/5 checked | 1 found"),
            (18, "2/5 | 1 found"),
            (12, "2/5"),
        ] {
            let mut page = app.page();
            page.origins = Some(OriginProgress {
                checked: 2,
                total: 5,
                found: 1,
            });
            let mut bytes = Vec::new();
            draw(&mut bytes, page, (cols, 30), false)?;
            let screen = String::from_utf8(bytes)?;
            assert!(screen.contains(&format!(";2H{expected}\x1b[")));
        }
        Ok(())
    }

    #[test]
    fn issue_summary_stays_visible_with_active_lookups_in_a_compact_terminal() -> Result<()> {
        let home = tempfile::tempdir()?;
        let app = App::open(home.path(), Forge::default())?;
        for size in [(80, 24), (36, 12)] {
            let mut page = app.page();
            page.issue_summary = Some("F Issues · TLS error 2".into());
            page.origins = Some(OriginProgress {
                checked: 2,
                total: 3,
                found: 0,
            });
            page.note = "Searching GitHub for 1 origin…".into();
            let mut bytes = Vec::new();
            draw(&mut bytes, page, size, false)?;
            let screen = String::from_utf8(bytes)?;
            assert!(screen.contains("F Issues · TLS error 2"));
            assert!(screen.contains("2/3 checked | 0 found"));
        }
        Ok(())
    }

    #[test]
    fn home_keeps_commands_together_at_wide_and_compact_sizes() -> Result<()> {
        let home = tempfile::tempdir()?;
        let app = App::open(home.path(), Forge::default())?;
        for size in [(120, 30), (80, 24), (36, 12)] {
            let mut bytes = Vec::new();
            draw(&mut bytes, app.page(), size, false)?;
            let screen = String::from_utf8(bytes)?;
            let position = |text: &str| -> (usize, usize) {
                let (before, _) = screen.split_once(text).unwrap();
                let (_, movement) = before.rsplit_once("\x1b[").unwrap();
                let (coordinates, _) = movement.split_once('H').unwrap();
                let (row, col) = coordinates.split_once(';').unwrap();
                (row.parse().unwrap(), col.parse().unwrap())
            };
            let (version_y, version_x) = position("Squirrel v");
            assert_eq!(position("Manage skills"), (version_y + 1, version_x));
            assert_eq!(version_x > 2, size.0 >= 80);
            assert_eq!(screen.contains(MARK[1]), size.0 >= 80);

            let (first, x) = position("1. List");
            assert_eq!(position("5. Remove"), (first + 4, x));
            assert_eq!(position("↑↓ / 1–5 Select"), (first + 6, x));
            assert_eq!(position("Q Quit").0 > first + 6, size.0 == 36);
        }
        Ok(())
    }
}
