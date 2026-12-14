# OCR check on rten 0.28.0 (2026-12-13)

Models from Hugging Face, PaddlePaddle: PP-OCRv6_small_det_onnx (9.9 MB),
PP-OCRv6_small_rec_onnx (21.2 MB), eslav_PP-OCRv5_mobile_rec_onnx (7.9 MB). Test images rendered
with pango-view (DejaVu Sans, Noto Sans CJK SC), one page also rotated by 2 degrees.

- All three models load in rten 0.28.0 (9 to 15 ms) and run with no missing operators.
- PP-OCRv6 small reads English, German (ö ü ß), French, Italian, Spanish and Chinese lines
  exactly, confidence 0.98 to 1.00, 14 to 28 ms per line on this laptop's CPU.
- PP-OCRv6 small has no Cyrillic: Russian comes out as spaces. eslav PP-OCRv5 reads it exactly
  (0.99), but turns German ß into B: pick the model per line (letters times confidence) or by
  the languages the person chose.
- Detection finds all five lines of a mixed page in about 105 ms, also when tilted by 2 degrees;
  on the tilted page v6 lost one letter at a box edge ("PEG"): rotated boxes will fix it.
- Peak memory of the whole run: 129 MiB. The test program with rten and image is 7.1 MB (release, unstripped); models 38 MB.
