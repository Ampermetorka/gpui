//! Lays out lines of simple text from a cache of their shaped words.
//!
//! cosmic-text 0.19 also caches shaped words, but looks each one up by its text and all attributes
//! of its font. Before that, it resolves the direction of every character, and it shapes each pair
//! of punctuation where a line can break to see whether the font joins the two. Characters that the
//! font lacks, such as Chinese ones, are looked up in other fonts each time. Simple text needs that
//! once for each word. Words are still shaped and broken as cosmic-text does it, so both paths lay
//! out the same glyphs at the same positions.

use std::{iter::Peekable, mem, slice, sync::Arc};

use super::{
    CosmicTextSystemState, LoadedFont, charmap_covers, choose_fallback::LONG_PART, span_font_id,
};
use cosmic_text::{AttrsList, ShapeWord, Shaping};
use gpui::{
    FontId, FontRun, GlyphId, LineLayout, Pixels, ShapedGlyph, ShapedGlyphs, ShapedRun, point,
};
use gpui_util::collections::FxHashMap;
use unicode_linebreak::linebreaks;
use unicode_properties::UnicodeEmoji as _;
use unicode_segmentation::GraphemeCursor;

/// The words of simple lines that were shaped so far.
#[derive(Default)]
pub(super) struct SimpleWords {
    fonts: FxHashMap<FontId, FontWords>,
    /// Glyphs of the current run. Kept to reuse the allocation.
    glyphs: Vec<ShapedGlyph>,
}

/// The words of text in a font.
#[derive(Default)]
struct FontWords {
    words: FxHashMap<Box<str>, SimpleWord>,
    /// Whether the font joins two punctuation characters. `None` if it can't draw them by itself.
    joined_pairs: FxHashMap<[char; 2], Option<bool>>,
}

struct SimpleWord {
    /// `None` if the glyphs depend on the text around the word.
    glyphs: Option<Box<[SimpleGlyph]>>,
    /// The fallbacks for the first and the last character, as indices into those that the
    /// application chose. A fallback is kept for the next characters as long as it has them.
    fallbacks: [Option<u16>; 2],
    /// Whether a line had this word since the last [`SimpleWords::trim`].
    is_used: bool,
}

/// A glyph of a shaped word, with lengths in ems.
struct SimpleGlyph {
    /// The font of the text, or another one that has the character.
    font_id: FontId,
    id: GlyphId,
    is_emoji: bool,
    /// The byte offset in the word.
    start: usize,
    x_advance: f32,
    x_offset: f32,
    y_offset: f32,
}

impl SimpleWords {
    /// Removes the words that no line had since the last call.
    pub(super) fn trim(&mut self) {
        for font in self.fonts.values_mut() {
            font.words.retain(|_, word| mem::take(&mut word.is_used));
        }
    }
}

impl CosmicTextSystemState {
    /// Lays out a line of simple text and emoji with the same result as
    /// `layout_line_no_separators`. Returns `None` for other lines.
    pub(super) fn layout_simple_line(
        &mut self,
        text: &str,
        font_size: Pixels,
        font_runs: &[FontRun],
    ) -> Option<LineLayout> {
        if text.is_empty()
            || !self.runs_are_shaped_apart(text, font_runs)
            || !text.chars().all(|ch| is_simple(ch) || is_symbol(ch))
        {
            return None;
        }
        let mut words = mem::take(&mut self.simple_words);
        let promoted_faces = self.promoted_system_faces.len();
        let layout = self.layout_simple_words(text, font_size, font_runs, &mut words);
        if self.promoted_system_faces.len() != promoted_faces {
            // A word needed a new font, in which cosmic-text could draw the other words too.
            return None;
        }
        words.glyphs.clear();
        self.simple_words = words;
        if layout.is_some() {
            self.trim_shaped_words(text.len());
        }
        layout
    }

    /// Whether the runs cover the text, and cosmic-text shapes no letters of two runs together, as
    /// it does if their fonts differ only in features or fallbacks.
    fn runs_are_shaped_apart(&self, text: &str, font_runs: &[FontRun]) -> bool {
        let mut end = 0;
        let mut previous = None;
        for run in font_runs.iter().filter(|run| run.len > 0) {
            end += run.len;
            if !text.is_char_boundary(end) {
                return false;
            }
            if let Some(previous) = previous.replace(run.font_id)
                && previous != run.font_id
                && !self.fonts_are_shaped_apart(previous, run.font_id)
            {
                return false;
            }
        }
        end == text.len()
    }

    fn fonts_are_shaped_apart(&self, a: FontId, b: FontId) -> bool {
        let (a, b) = (self.loaded_font(a), self.loaded_font(b));
        let face = |font: &LoadedFont| self.font_system.db().face(font.font.id());
        let (Some(a_face), Some(b_face)) = (face(a), face(b)) else {
            return false;
        };
        let differs = a.weight != b.weight
            || a_face.style != b_face.style
            || a_face.stretch != b_face.stretch
            || a_face.families.first() != b_face.families.first();
        // cosmic-text looks for joined punctuation with the features of the first run.
        differs && a.features == b.features
    }

    fn layout_simple_words(
        &mut self,
        text: &str,
        font_size: Pixels,
        font_runs: &[FontRun],
        words: &mut SimpleWords,
    ) -> Option<LineLayout> {
        let SimpleWords { fonts, glyphs } = words;
        let (ascent, descent) = self.ascent_and_descent(text, font_size, font_runs);
        let size = f32::from(font_size);
        let mut runs = Vec::with_capacity(1);
        let mut line_width = 0.0;
        let mut x = 0.0;
        let mut font_of_run = None;
        let mut fonts_of_words = FontsOfText::new(font_runs);
        let mut fonts_of_pairs = fonts_of_words.clone();
        let mut next_runs = font_runs.iter();
        let mut run_end = 0;
        let mut fallback = None;
        let mut start = 0;
        for (end, _) in linebreaks(text) {
            if let Some(pair) = punctuation_around(text, end) {
                if !is_cluster_boundary(text, end + 1) {
                    // cosmic-text looks for joined punctuation in the font of the emoji.
                    return None;
                }
                let (font_id, _) = fonts_of_pairs.font_at(end)?;
                let joined_pairs = &mut fonts.entry(font_id).or_default().joined_pairs;
                let is_joined = joined_pairs
                    .entry(pair)
                    .or_insert_with(|| self.joins_punctuation(pair, font_id));
                if (*is_joined)? {
                    continue;
                }
            } else if !is_cluster_boundary(text, end) {
                return None;
            }
            // Each space before a break is a word of its own.
            let spaces_start = start + text[start..end].trim_end().len();
            let word = (start < spaces_start).then_some(start..spaces_start);
            let spaces = text[spaces_start..end]
                .char_indices()
                .map(|(offset, space)| {
                    spaces_start + offset..spaces_start + offset + space.len_utf8()
                });
            for word in word.into_iter().chain(spaces) {
                while run_end <= word.start {
                    run_end += next_runs.next()?.len;
                    fallback = None;
                }
                // A fallback can draw text of two runs together.
                let can_need_fallback = word.end <= run_end;
                let mut word_width = 0.0;
                let mut part_start = word.start;
                while part_start < word.end {
                    let (font_id, font_end) = fonts_of_words.font_at(part_start)?;
                    let part_end = font_end.min(word.end);
                    let part = &text[part_start..part_end];
                    let words = &mut fonts.entry(font_id).or_default().words;
                    let shaped = match words.get_mut(part) {
                        Some(shaped) => shaped,
                        None => {
                            let shaped = self.shape_word(part, font_id, can_need_fallback)?;
                            words.entry(part.into()).or_insert(shaped)
                        }
                    };
                    shaped.is_used = true;
                    let [first, last] = shaped.fallbacks;
                    if first.is_some()
                        && first != fallback
                        && fallback
                            .is_some_and(|fallback| self.fallback_has(fallback, part, font_id))
                    {
                        return None;
                    }
                    fallback = last;
                    let shaped = shaped.glyphs.as_ref()?;
                    if !can_need_fallback && shaped.iter().any(|glyph| glyph.font_id != font_id) {
                        return None;
                    }
                    for glyph in shaped {
                        if let Some(previous) = font_of_run.replace(glyph.font_id)
                            && previous != glyph.font_id
                        {
                            runs.push(shaped_run(previous, glyphs));
                        }
                        let advance = size * glyph.x_advance;
                        glyphs.push(ShapedGlyph {
                            id: glyph.id,
                            position: point(
                                (x + size * glyph.x_offset).into(),
                                (0.0 - size * glyph.y_offset).into(),
                            ),
                            index: part_start + glyph.start,
                            is_emoji: glyph.is_emoji,
                        });
                        x += advance;
                        word_width += advance;
                    }
                    part_start = part_end;
                }
                // cosmic-text adds up the widths of words, which rounds differently from `x`.
                line_width += word_width;
            }
            start = end;
        }
        runs.push(shaped_run(font_of_run?, glyphs));
        Some(LineLayout {
            font_size,
            width: line_width.into(),
            ascent: ascent.into(),
            descent: descent.into(),
            runs,
            len: text.len(),
        })
    }

    /// Whether a font draws two punctuation characters differently next to each other. cosmic-text
    /// keeps them in one word then.
    fn joins_punctuation(&mut self, pair: [char; 2], font_id: FontId) -> Option<bool> {
        let word = String::from_iter(pair);
        if !self.has_simple_glyphs(&word, font_id) {
            return None;
        }
        let glyphs = self.shape_simple_word(&word, font_id)?;
        let charmap = self.loaded_font(font_id).font.as_swash().charmap();
        let has_own_glyphs = || {
            let own = pair.map(|ch| GlyphId(charmap.map(ch).into()));
            glyphs.iter().map(|glyph| glyph.id).eq(own)
        };
        Some(glyphs.len() < pair.len() || (glyphs.len() == pair.len() && !has_own_glyphs()))
    }

    /// Whether a word is drawn in its own font alone.
    fn has_simple_glyphs(&self, word: &str, font_id: FontId) -> bool {
        word.chars()
            .all(|ch| is_simple(ch) && charmap_covers(&self.loaded_fonts, font_id, ch))
    }

    /// Shapes a word, or a part of it if `can_need_fallback` is false.
    fn shape_word(
        &mut self,
        word: &str,
        font_id: FontId,
        can_need_fallback: bool,
    ) -> Option<SimpleWord> {
        let (glyphs, fallbacks) = if self.has_simple_glyphs(word, font_id) {
            (self.shape_simple_word(word, font_id), [None; 2])
        } else if can_need_fallback {
            let glyphs = self.shape_word_with_fallbacks(word, font_id);
            (glyphs, self.fallbacks_at_ends(word, font_id))
        } else {
            return None;
        };
        Some(SimpleWord {
            glyphs,
            fallbacks,
            is_used: true,
        })
    }

    /// Shapes a word or a part of it in its own font.
    fn shape_simple_word(&mut self, word: &str, font_id: FontId) -> Option<Box<[SimpleGlyph]>> {
        let properties = self.font_match_properties(font_id)?;
        let attrs = properties.attributes(font_id, &properties.primary_family_name);
        let shaped = self.shape_with_attributes(word, &AttrsList::new(&attrs));
        let glyphs = self.simple_glyphs(&shaped)?;
        let is_simple = glyphs.iter().all(|glyph| glyph.font_id == font_id);
        is_simple.then_some(glyphs)
    }

    /// Shapes a word that needs other fonts, which are chosen as `layout_line_no_separators` does.
    fn shape_word_with_fallbacks(
        &mut self,
        word: &str,
        font_id: FontId,
    ) -> Option<Box<[SimpleGlyph]>> {
        let len = word.len();
        if len >= LONG_PART {
            return None;
        }
        let (mut attrs_list, _) = self.text_attributes(word, &[FontRun { len, font_id }]);
        let mut shaped = self.shape_with_attributes(word, &attrs_list);
        if self.promote_missing_system_fallbacks(word, len, &attrs_list, [&shaped]) {
            return None;
        }
        if self.prefer_fallback_families(word, len, &mut attrs_list, [&shaped]) {
            shaped = self.shape_with_attributes(word, &attrs_list);
        }
        self.simple_glyphs(&shaped)
    }

    /// The fallbacks for the first and the last character of a word, see [`SimpleWord::fallbacks`].
    fn fallbacks_at_ends(&mut self, word: &str, font_id: FontId) -> [Option<u16>; 2] {
        let len = word.len();
        let chain = Arc::clone(&self.loaded_font(font_id).user_fallback_chain);
        let spans = self.user_fallback_spans(word, 0, &FontRun { len, font_id }, &chain);
        [spans.first(), spans.last()].map(|span| u16::try_from(span?.2?).ok())
    }

    /// Whether a fallback of a font has the first character of a word.
    fn fallback_has(&mut self, fallback: u16, word: &str, font_id: FontId) -> bool {
        let chain = Arc::clone(&self.loaded_font(font_id).user_fallback_chain);
        let fallback = chain.get(usize::from(fallback));
        fallback
            .zip(word.chars().next())
            .is_some_and(|(fallback, ch)| self.user_fallback_covers_char(fallback, ch))
    }

    fn shape_with_attributes(&mut self, word: &str, attrs_list: &AttrsList) -> ShapeWord {
        // Keep the word out of the cache of cosmic-text, since it gets cached here.
        let shared_words = mem::take(&mut self.font_system.shape_run_cache);
        let shaped = ShapeWord::new(
            &mut self.font_system,
            word,
            attrs_list,
            0..word.len(),
            unicode_bidi::Level::ltr(),
            false,
            Shaping::Advanced,
        );
        self.font_system.shape_run_cache = shared_words;
        shaped
    }

    /// The glyphs of a word. Returns `None` if a character has none, or if
    /// `layout_line_no_separators` changes their order or height.
    fn simple_glyphs(&mut self, word: &ShapeWord) -> Option<Box<[SimpleGlyph]>> {
        let is_simple = !word.glyphs.is_empty()
            && word
                .glyphs
                .iter()
                .all(|glyph| glyph.glyph_id != 0 && glyph.y_advance == 0.0)
            && word.glyphs.is_sorted_by(|a, b| {
                a.start != b.start || a.x_advance != 0.0 || b.x_advance == 0.0
            });
        if !is_simple {
            return None;
        }
        let glyphs = word.glyphs.iter().map(|glyph| {
            let font_id = span_font_id(glyph.metadata);
            let font_id = self.glyph_font(font_id, glyph.font_id, glyph.font_weight)?;
            let id = GlyphId(glyph.glyph_id.into());
            Some(SimpleGlyph {
                font_id,
                id,
                is_emoji: self.loaded_font(font_id).face_info.is_color_glyph(id),
                start: glyph.start,
                x_advance: glyph.x_advance,
                x_offset: glyph.x_offset,
                y_offset: glyph.y_offset,
            })
        });
        glyphs.collect()
    }
}

/// Finds the fonts of text at increasing offsets.
#[derive(Clone)]
struct FontsOfText<'a> {
    next_runs: Peekable<slice::Iter<'a, FontRun>>,
    font_id: Option<FontId>,
    end: usize,
}

impl<'a> FontsOfText<'a> {
    fn new(font_runs: &'a [FontRun]) -> Self {
        Self {
            next_runs: font_runs.iter().peekable(),
            font_id: None,
            end: 0,
        }
    }

    /// The font at `offset`, and the end of the text around it in the same font.
    fn font_at(&mut self, offset: usize) -> Option<(FontId, usize)> {
        while let Some(run) = self
            .next_runs
            .next_if(|run| self.end <= offset || run.len == 0 || self.font_id == Some(run.font_id))
        {
            if run.len > 0 {
                self.font_id = Some(run.font_id);
                self.end += run.len;
            }
        }
        self.font_id.map(|font_id| (font_id, self.end))
    }
}

/// Moves the glyphs into a run without spare capacity, since layouts stay in caches.
fn shaped_run(font_id: FontId, glyphs: &mut Vec<ShapedGlyph>) -> ShapedRun {
    let run = ShapedRun {
        font_id,
        glyphs: ShapedGlyphs::from_vec(glyphs.as_slice().to_vec()),
    };
    glyphs.clear();
    run
}

/// The ASCII punctuation before and after `offset`, if there is some on both sides.
fn punctuation_around(text: &str, offset: usize) -> Option<[char; 2]> {
    let around = text.as_bytes().get(offset.checked_sub(1)?..=offset)?;
    around
        .iter()
        .all(u8::is_ascii_punctuation)
        .then(|| [around[0].into(), around[1].into()])
}

/// Whether no cluster crosses `offset`, where a line can break.
fn is_cluster_boundary(text: &str, offset: usize) -> bool {
    text[offset..].chars().next().is_none_or(is_simple)
        || GraphemeCursor::new(offset, text.len(), true).is_boundary(text, 0) == Ok(true)
}

/// Whether a character that isn't simple is a symbol or part of an emoji, drawn from left to right.
fn is_symbol(ch: char) -> bool {
    matches!(ch, '\u{2460}'..='\u{27bf}') || ch.is_emoji_char_or_emoji_component()
}

/// Whether a character is drawn from left to right, is neither an emoji nor part of a cluster,
/// and takes no space other than that of its glyph.
fn is_simple(ch: char) -> bool {
    if ch >= '\u{2e80}' {
        return is_simple_cjk(ch);
    }
    matches!(
        ch,
        ' '..='~'
            | '\u{a0}'..='\u{ac}' // Latin, up to the soft hyphen
            | '\u{ae}'..='\u{2ff}'
            | '\u{370}'..='\u{482}' // Greek and Cyrillic, up to its combining marks
            | '\u{48a}'..='\u{58f}' // Cyrillic and Armenian
            | '\u{1e00}'..='\u{1fff}' // Additional Latin and Greek
            | '\u{2010}'..='\u{2027}' // Punctuation
            | '\u{2030}'..='\u{205e}'
            | '\u{2070}'..='\u{20cf}' // Superscripts, subscripts and currencies
            | '\u{2100}'..='\u{2319}' // Letterlike symbols, arrows and operators
    )
}

/// Like [`is_simple`], for the characters of Chinese, Japanese and Korean text.
fn is_simple_cjk(ch: char) -> bool {
    matches!(
        ch,
        '\u{2e80}'..='\u{3029}' // Ideographs and punctuation, up to combining marks
            | '\u{3030}'..='\u{3098}'
            | '\u{309b}'..='\u{4dbf}'
            | '\u{4e00}'..='\u{9fff}'
            | '\u{ac00}'..='\u{d7a3}'
            | '\u{f900}'..='\u{faff}'
            | '\u{ff00}'..='\u{ff9d}' // Fullwidth and halfwidth forms, up to combining marks
            | '\u{ffe0}'..='\u{ffee}'
            | '\u{20000}'..='\u{3134f}'
    )
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::super::tests::{rename_family, with_weight};
    use super::*;
    use crate::CosmicTextSystem;
    use gpui::{Font, FontFallbacks, FontFeatures, FontWeight, PlatformTextSystem as _, font, px};
    use unicode_bidi::BidiClass::{BN, CS, EN, ES, ET, L, NSM, ON, WS};
    use unicode_segmentation::UnicodeSegmentation as _;

    const PLEX: &[u8] =
        include_bytes!("../../../../assets/fonts/ibm-plex-sans/IBMPlexSans-Regular.ttf");
    const PLEX_SEMIBOLD: &[u8] =
        include_bytes!("../../../../assets/fonts/ibm-plex-sans/IBMPlexSans-SemiBold.ttf");
    const PLEX_ITALIC: &[u8] =
        include_bytes!("../../../../assets/fonts/ibm-plex-sans/IBMPlexSans-Italic.ttf");
    /// Joins punctuation, such as `->`.
    const LILEX: &[u8] = include_bytes!("../../../../assets/fonts/lilex/Lilex-Regular.ttf");
    const FEATURES: &[u8] = include_bytes!("../../../gpui/test_fonts/GpuiTestFeatures.ttf");
    const VARIABLE: &[u8] = include_bytes!("../../../gpui/test_fonts/GpuiTestVariable.ttf");
    const COLOR: &[u8] = include_bytes!("../../../gpui/test_fonts/GpuiTestColor.ttf");
    const EMOJI: &[u8] = include_bytes!("../../../gpui/test_fonts/GpuiTestEmoji.ttf");
    const TEST_FALLBACK: &[u8] =
        include_bytes!("../../../gpui/test_fonts/GpuiTestFallback-Regular.ttf");
    /// Has a glyph for every character.
    const TOFU: &[u8] = include_bytes!("../../../gpui_visual_tests/fonts/GpuiVisualTofu.ttf");

    const LINES: [&str; 14] = [
        "a",
        " ",
        "    let layout = system.layout_line(text, px(16.), &[FontRun { font_id, len }]);  ",
        "if (a != b && c->d >= 0 || !e) { return x[1]?.y::<T>(|z| z /= 2); } // => ok <!-- -->",
        "The quick brown fox jumps over the lazy dog - AV To Wa, office affluent fjord.",
        "Съешь ещё этих мягких французских булок, да выпей же чаю: «ёлки-палки» № 5",
        "Ґанок і їжак, Ђорђе, ўсё",
        "naïve café Ångström Łódź ½ × ± 20 °C © ® §",
        "10\u{a0}000 ₽ - 5 % = 9\u{a0}500 €, “quoted” ‘words’… \u{2014} end",
        "wrap-at-hyphens and/or/slashes https://example.com/a?b=c&d=e#f",
        "( spaced ) [ brackets ] \" quotes \" ' apostrophes '",
        "1 → 2 ≠ 3 ≤ ∞ ™",
        "x²+y³=z⁴ H₂O",
        "\u{a0}\u{a0}a \u{a0} b\u{a0}",
    ];

    const EMOJI_LINES: [&str; 13] = [
        "😀",
        "See you at seven, don't be late! 😀",
        "Привет 👋🏽 как дела?😀😀 Уже еду",
        "(😀), 😀! 👩\u{200d}💻: ok",
        "a👋b 😀\u{a0}😀 - 😀",
        "I ❤\u{fe0f} it",
        "🇯🇵🇯🇵 🇯 🇵🇯",
        "1\u{fe0f}\u{20e3}2",
        "21\u{fe0f}\u{20e3}",
        "1\u{fe0f}\u{20e3}2\u{fe0f}1\u{fe0f}\u{20e3}",
        "🏴\u{e0061}\u{e007f}🏴 x🏴\u{e0061}\u{e007f}.",
        "👋 👩💻\u{a0}👋🏽👋",
        "…😀… 5😀5 №😀",
    ];

    const FALLBACK_LINES: [&str; 11] = [
        "漢",
        "今天天气很好，我们去公园吧！",
        "「東京」へ行きます・カタカナー、ひらがな。",
        "안녕하세요, 오늘 뭐 해요?",
        "中文 and English（混合）text，2024年12月25日",
        "全角\u{3000}ＡＢＣ１２３ ｱｲｳ ￥",
        "① ★ → ❤ ☀ ─",
        "哈哈😀！ 好👋🏽的😀😀。",
        "Ա Ǫ Ѿ a漢\u{a0}漢b",
        "㈱ 々〆〇 豈 \u{20000}",
        "🎄 a\u{fe0f} ©\u{fe0f}",
    ];

    fn text_system(fonts: &[&'static [u8]]) -> CosmicTextSystem {
        let text_system = CosmicTextSystem::new_without_system_fonts("IBM Plex Sans");
        let fonts = fonts.iter().map(|font| Cow::Borrowed(*font)).collect();
        text_system.add_fonts(fonts).unwrap();
        text_system
    }

    /// Lays out a line in both ways. Returns whether it is a simple one.
    #[track_caller]
    fn check(
        text_system: &CosmicTextSystem,
        text: &str,
        size: f32,
        runs: &[(&Font, usize)],
    ) -> bool {
        let runs = runs.iter().map(|&(font, len)| FontRun {
            font_id: text_system.font_id(font).unwrap(),
            len,
        });
        let runs = runs.collect::<Vec<_>>();
        let mut state = text_system.0.write();
        let expected = state.layout_line_no_separators(text, px(size), &runs, true);
        // The second time, the words come from the cache.
        let simple = [(); 2].map(|_| state.layout_simple_line(text, px(size), &runs));
        for simple in simple.iter().flatten() {
            assert_eq!(
                format!("{simple:?}"),
                format!("{expected:?}"),
                "{text:?} {runs:?}"
            );
        }
        assert_eq!(simple[0].is_some(), simple[1].is_some(), "{text:?}");
        simple[0].is_some()
    }

    fn with_features(font: Font, features: &[(&str, u32)]) -> Font {
        let features = features
            .iter()
            .map(|&(tag, value)| (tag.parse().unwrap(), value));
        Font {
            features: FontFeatures::new(features),
            ..font
        }
    }

    #[test]
    fn simple_lines_have_the_layout_of_cosmic_text() {
        let text_system = text_system(&[PLEX, PLEX_SEMIBOLD, LILEX]);
        let plex = font("IBM Plex Sans");
        let lilex = font("Lilex");
        let fonts = [
            plex.clone(),
            plex.clone().bold(),
            with_features(plex.clone(), &[("kern", 0), ("liga", 0)]),
            Font {
                fallbacks: Some(FontFallbacks::from_fonts(vec!["Lilex".into()])),
                ..plex
            },
            lilex.clone(),
            with_features(lilex.clone(), &[("calt", 0)]),
            with_features(lilex, &[("zero", 1), ("ss01", 1)]),
        ];
        for font in &fonts {
            for text in LINES {
                for size in [0.0, 0.3, 11.0, 13.7, 14.0, 250.0] {
                    let is_simple = check(&text_system, text, size, &[(font, text.len())]);
                    assert!(is_simple, "{text:?} in {}", font.family);
                }
            }
        }
    }

    #[test]
    fn fonts_with_features_axes_and_colors_have_the_layout_of_cosmic_text() {
        let text_system = text_system(&[FEATURES, VARIABLE, COLOR]);
        let features = font("GpuiTestFeatures");
        let variable = font("GpuiTestVariable");
        let letters = "abcdefghijklmnopqrstuv";
        for (font, text) in [
            (&features, letters),
            (
                &with_features(features.clone(), &[("calt", 0), ("smcp", 1)]),
                letters,
            ),
            (&variable, "mmm"),
            (&variable.clone().bold(), "mmm"),
            (&font("GpuiTestColor"), "AAA"),
        ] {
            let is_simple = check(&text_system, text, 14.0, &[(font, text.len())]);
            assert!(is_simple, "{text:?} in {}", font.family);
        }
    }

    #[test]
    fn punctuation_is_joined_as_in_cosmic_text() {
        let text_system = text_system(&[PLEX, LILEX]);
        let punctuation = || (' '..='~').filter(char::is_ascii_punctuation);
        for font in ["Lilex", "IBM Plex Sans"].map(font) {
            for a in punctuation() {
                for b in punctuation() {
                    let text = format!("x{a}{b}y {a}{b} {a} {b}{a}{b}1{a}{b}ж{a}");
                    let is_simple = check(&text_system, &text, 14.0, &[(&font, text.len())]);
                    assert!(is_simple, "{text}");
                }
            }
        }
        let lilex = text_system.font_id(&font("Lilex")).unwrap();
        let state = text_system.0.read();
        let pairs = &state.simple_words.fonts[&lilex].joined_pairs;
        assert_eq!(pairs[&['-', '>']], Some(true));
        assert_eq!(pairs[&['}', '(']], Some(false));
    }

    #[test]
    fn lines_in_several_fonts_have_the_layout_of_cosmic_text() {
        let text_system = text_system(&[PLEX, PLEX_SEMIBOLD, PLEX_ITALIC, LILEX]);
        let plex = font("IBM Plex Sans");
        let semibold = Font {
            weight: FontWeight::SEMIBOLD,
            ..plex.clone()
        };
        let italic = plex.clone().italic();
        let lilex = font("Lilex");
        let without_kerning = with_features(plex.clone(), &[("kern", 0)]);
        for text in LINES {
            for (at, _) in text.char_indices() {
                for [first, second] in [
                    [&plex, &semibold],
                    [&semibold, &italic],
                    [&italic, &lilex],
                    [&lilex, &plex],
                ] {
                    let runs = [(first, at), (second, text.len() - at)];
                    check(&text_system, text, 14.0, &runs);
                }
                // Neighboring runs in one font are shaped together.
                let runs = [(&plex, at), (&lilex, 0), (&plex, text.len() - at)];
                let whole = check(&text_system, text, 14.0, &[(&plex, text.len())]);
                assert_eq!(check(&text_system, text, 14.0, &runs), whole);
                let runs = [(&plex, at), (&without_kerning, text.len() - at)];
                assert!(at == 0 || !check(&text_system, text, 14.0, &runs));
            }
        }
        // cosmic-text looks for joined punctuation with the features of the first run.
        let without_joining = with_features(plex.clone(), &[("calt", 0)]);
        let runs = [(&without_joining, 1), (&lilex, 3)];
        assert!(!check(&text_system, "a->b", 14.0, &runs));
        let text = "bold and plain";
        assert!(check(
            &text_system,
            text,
            14.0,
            &[(&semibold, 4), (&plex, 10)]
        ));
        assert!(!check(
            &text_system,
            text,
            14.0,
            &[(&semibold, 4), (&plex, 9)]
        ));
    }

    /// Checks lines of two runs that end anywhere, such as within an emoji.
    fn check_two_runs(text_system: &CosmicTextSystem, text: &str, font: &Font, others: &[&Font]) {
        for (at, _) in text.char_indices() {
            for &other in others {
                let lens = [at, text.len() - at];
                check(
                    text_system,
                    text,
                    14.0,
                    &[(font, lens[0]), (other, lens[1])],
                );
                check(
                    text_system,
                    text,
                    14.0,
                    &[(other, lens[0]), (font, lens[1])],
                );
            }
        }
    }

    #[test]
    fn lines_with_emoji_have_the_layout_of_cosmic_text() {
        let text_system = text_system(&[PLEX, PLEX_SEMIBOLD, LILEX, EMOJI]);
        let plex = font("IBM Plex Sans");
        let with_fallback = Font {
            fallbacks: Some(FontFallbacks::from_fonts(vec!["GpuiTestEmoji".into()])),
            ..plex.clone()
        };
        let without_joining = with_features(plex.clone(), &[("ccmp", 0), ("kern", 0)]);
        let semibold = Font {
            weight: FontWeight::SEMIBOLD,
            ..plex.clone()
        };
        let emoji = font("GpuiTestEmoji");
        for text in EMOJI_LINES {
            for font in [&plex, &semibold, &with_fallback] {
                for size in [0.3, 13.7, 14.0, 250.0] {
                    let is_simple = check(&text_system, text, size, &[(font, text.len())]);
                    assert!(is_simple, "{text:?}");
                }
            }
            check(&text_system, text, 14.0, &[(&without_joining, text.len())]);
            let others = [&plex, &semibold, &without_joining, &emoji];
            check_two_runs(&text_system, text, &plex, &others);
        }
        let text = "bold 😀 plain";
        let runs = [(&semibold, "bold 😀".len()), (&plex, " plain".len())];
        assert!(check(&text_system, text, 14.0, &runs));
    }

    #[test]
    fn lines_in_fallback_fonts_have_the_layout_of_cosmic_text() {
        let text_system = text_system(&[PLEX, PLEX_SEMIBOLD, LILEX, EMOJI]);
        // For semibold text, cosmic-text finds the second font, but the first one is preferred.
        text_system
            .add_fonts(vec![
                Cow::Owned(rename_family(TOFU, "GpuiVisualTofu", "Noto Sans Mono")),
                Cow::Owned(with_weight(TOFU, 600).unwrap()),
            ])
            .unwrap();
        let plex = font("IBM Plex Sans");
        let semibold = Font {
            weight: FontWeight::SEMIBOLD,
            ..plex.clone()
        };
        let lilex = font("Lilex");
        let with_fallback = Font {
            fallbacks: Some(FontFallbacks::from_fonts(vec!["GpuiVisualTofu".into()])),
            ..plex.clone()
        };
        for text in FALLBACK_LINES {
            for font in [&plex, &semibold, &lilex, &with_fallback] {
                for size in [0.3, 13.7, 14.0, 250.0] {
                    let is_simple = check(&text_system, text, size, &[(font, text.len())]);
                    assert!(is_simple, "{text:?} in {font:?}");
                }
            }
            let others = [&plex, &semibold, &lilex, &with_fallback];
            check_two_runs(&text_system, text, &plex, &others);
        }
        let text = "bold 漢字 plain";
        let runs = [(&semibold, "bold 漢".len()), (&plex, "字 plain".len())];
        assert!(check(&text_system, text, 14.0, &runs));
        // The fallbacks of long words are chosen before they are shaped.
        for (len, expected) in [(21, true), (22, false)] {
            let text = "★".repeat(len);
            let is_simple = check(&text_system, &text, 14.0, &[(&plex, text.len())]);
            assert_eq!(is_simple, expected, "{len}");
        }
    }

    #[test]
    fn chosen_fallbacks_are_kept_as_in_cosmic_text() {
        let text_system = text_system(&[TEST_FALLBACK, PLEX, TOFU]);
        // The font has only "m" and "y".
        let font = Font {
            fallbacks: Some(FontFallbacks::from_fonts(vec![
                "IBM Plex Sans".into(),
                "GpuiVisualTofu".into(),
            ])),
            ..font("GpuiTestFallback")
        };
        for (text, expected) in [
            ("a漢", true),
            ("a漢ya", true),
            ("漢 a", true),
            ("漢漢", true),
            // The letter gets the font of the character before it.
            ("漢a", false),
            ("a漢a", false),
            ("a，a", false),
        ] {
            let is_simple = check(&text_system, text, 14.0, &[(&font, text.len())]);
            assert_eq!(is_simple, expected, "{text:?}");
        }
        // Each run starts without a fallback.
        let runs = [(&font, "漢".len()), (&font, "a".len())];
        assert!(check(&text_system, "漢a", 14.0, &runs));
    }

    #[test]
    fn new_fonts_empty_the_cache_of_words() {
        let mut system_db = cosmic_text::fontdb::Database::new();
        system_db.load_font_data(EMOJI.to_vec());
        system_db.load_font_data(TOFU.to_vec());
        let text_system =
            CosmicTextSystem::from_locale_and_system_db("en-US".into(), system_db, "IBM Plex Sans");
        text_system.add_fonts(vec![Cow::Borrowed(PLEX)]).unwrap();
        let font_id = text_system.font_id(&font("IBM Plex Sans")).unwrap();
        let mut state = text_system.0.write();
        let mut layout = |text: &str| {
            let len = text.len();
            let layout = state.layout_simple_line(text, px(14.0), &[FontRun { len, font_id }]);
            (layout.is_some(), state.simple_words.fonts.len())
        };
        assert_eq!(layout("word"), (true, 1));
        for text in ["word 😀", "word 漢"] {
            assert_eq!(layout(text), (false, 0));
            assert_eq!(layout(text), (true, 1));
        }
    }

    #[test]
    fn other_lines_are_left_to_cosmic_text() {
        let text_system = text_system(&[PLEX, LILEX, EMOJI]);
        let plex = font("IBM Plex Sans");
        for text in [
            "",
            "tab\t",
            "form\u{c}feed",
            "e\u{301}",
            "soft\u{ad}hyphen",
            "thin\u{2009}space",
            "😀\u{fe0e}",
            "a\u{200b}b",
            "\u{5d0}\u{5d1}",
            "\u{5d0}\u{fe0f}",
            // A line can break within these.
            " \u{fe0f}",
            "😀🏽",
            // cosmic-text looks for joined punctuation in the font of the emoji.
            "!#\u{fe0f}",
            // No font has these.
            "🎄",
            "漢字",
            "Ա",
        ] {
            let is_simple = check(&text_system, text, 14.0, &[(&plex, text.len())]);
            assert!(!is_simple, "{text:?}");
        }
    }

    #[test]
    fn words_leave_the_cache_when_unused_or_when_fonts_change() {
        let text_system = text_system(&[PLEX]);
        let plex = font("IBM Plex Sans");
        let layout = |text: &str| assert!(check(&text_system, text, 14.0, &[(&plex, text.len())]));
        let font_id = text_system.font_id(&plex).unwrap();
        let is_cached = |word: &str| {
            let state = text_system.0.read();
            let words = state.simple_words.fonts.get(&font_id);
            words.is_some_and(|font| font.words.contains_key(word))
        };
        layout("first");
        assert!(is_cached("first"));
        for line in 0..2_000 {
            layout(&format!("line {line} of the text"));
        }
        assert!(is_cached("text"));
        assert!(!is_cached("first"));
        layout(&"word ".repeat(super::super::SHAPED_TEXT_BEFORE_TRIM));
        assert!(!is_cached("word"));
        layout("kept dropped");
        text_system.0.write().simple_words.trim();
        layout("kept");
        text_system.0.write().simple_words.trim();
        assert!(is_cached("kept"));
        assert!(!is_cached("dropped"));
        text_system.add_fonts(vec![Cow::Borrowed(LILEX)]).unwrap();
        assert!(!is_cached("kept"));
    }

    #[test]
    fn simple_characters_need_no_rules_of_their_own() {
        for ch in ('\0'..=char::MAX).filter(|&ch| is_simple(ch)) {
            let class = unicode_bidi::bidi_class(ch);
            assert!(
                matches!(class, CS | EN | ES | ET | L | ON | WS),
                "{ch:?} {class:?}"
            );
            assert!(!super::super::asks_for_emoji(ch), "{ch:?}");
            assert!(!super::super::has_complex_script(
                ch.encode_utf8(&mut [0; 4])
            ));
            let clusters = format!("{ch}a{ch}{ch}").graphemes(true).count();
            assert_eq!(clusters, 4, "{ch:?}");
        }
        for ch in ('\0'..=char::MAX).filter(|&ch| is_symbol(ch)) {
            let class = unicode_bidi::bidi_class(ch);
            assert!(
                matches!(class, BN | CS | EN | ES | ET | L | NSM | ON | WS),
                "{ch:?} {class:?}"
            );
            assert!(!super::super::has_complex_script(
                ch.encode_utf8(&mut [0; 4])
            ));
        }
    }
}
