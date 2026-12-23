gpui: `ListState::scroll_by` moves a list up by the whole distance right after
`scroll_to_end`, `set_follow_mode(FollowMode::Tail)` or a scroll past the last
item, before the list is drawn again. It used to lose up to a viewport of it, and
a list in `FollowMode::Tail` went back to following its end.
