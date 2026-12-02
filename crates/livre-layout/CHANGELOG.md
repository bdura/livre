# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and
this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- The `livre-layout` crate, grouping the runs of a `livre` page into lines and
  paragraphs from their geometry alone, with `Thresholds` to tune the rules.
- `lines`, which groups consecutive runs sharing a baseline into `Line`s, with a
  space synthesised in `Line::text` where two runs are a word gap apart.
- `paragraphs`, which groups consecutive lines stacked and aligned on their start
  into `Paragraph`s.
- `group`, runs to paragraphs in one call, and `join`, paragraphs to plain text.
- `Line::bounds` and `Paragraph::bounds`, the rectangles they cover on the page.
