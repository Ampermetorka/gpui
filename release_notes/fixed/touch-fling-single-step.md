gpui: Step a touch fling once per frame when a flick replaces an earlier fling
before the next frame. Every such flick used to add one more hit test and scroll
event to each frame of the fling.
