"""Convierte el traductor inglés → español de Tinta (opus-mt-tc-big-en-es) a ONNX int8.

Genera en la carpeta de salida lo que publica la release `modelo-traductor-v1`:

  encoder_model_int8.onnx         codificador, cuantizado a 8 bits
  decoder_model_merged_int8.onnx  decodificador con caché (un solo archivo), 8 bits
  tokenizer.json                  tokenizador para la crate `tokenizers` de Rust
  config.json                     configuración del modelo (ids especiales, capas…)
  LICENSE-modelo.txt              licencia CC-BY-4.0 y atribución

y comprueba que el tokenizador da los mismos ids que el original (MarianTokenizer) y
que el modelo convertido traduce igual que el de referencia.

Uso (con uv; nada se instala en el sistema):

  uv run --python 3.11 --with "optimum[onnxruntime]==1.23.3" --with "transformers==4.46.3" \
      --with sentencepiece --with "torch==2.5.1" --with protobuf \
      tools/convert-translator.py <salida> [frases.txt]

`frases.txt` (opcional): una frase en inglés por línea para la comprobación.
"""

import hashlib
import json
import shutil
import sys
import tempfile
from pathlib import Path

REPO = "Helsinki-NLP/opus-mt-tc-big-en-es"

LICENSE = """Modelo de traducción: opus-mt-tc-big-en-es
Autores: Helsinki-NLP (Language Technology Research Group, University of Helsinki)
Origen: https://huggingface.co/Helsinki-NLP/opus-mt-tc-big-en-es
Licencia: Creative Commons Attribution 4.0 International (CC-BY-4.0)
          https://creativecommons.org/licenses/by/4.0/

Cambios: convertido a ONNX y cuantizado a 8 bits (int8) para Tinta; tokenizador
convertido al formato tokenizer.json. Citación del modelo original:

  Tiedemann, J. and Thottingal, S. (2020). OPUS-MT — Building open translation
  services for the World. EAMT 2020.
"""

DEFAULT_SENTENCES = [
    "Recurrent neural networks have been firmly established as state of the art approaches in sequence modeling.",
    "The Transformer allows for significantly more parallelization after being trained for as little as twelve hours on eight P100 GPUs.",
    "In all but a few cases, however, such attention mechanisms are used in conjunction with a recurrent network.",
    "This inherently sequential nature precludes parallelization within training examples.",
    "We call our particular attention \"Scaled Dot-Product Attention\" (Figure 2).",
]


def build_tokenizer(src_dir: Path):
    """tokenizer.json equivalente a MarianTokenizer: piezas de source.spm, ids de vocab.json."""
    from tokenizers import Regex, Tokenizer, decoders, normalizers, pre_tokenizers, processors
    from tokenizers.models import Unigram
    from transformers.convert_slow_tokenizer import import_protobuf

    pb = import_protobuf()
    proto = pb.ModelProto()
    proto.ParseFromString((src_dir / "source.spm").read_bytes())
    scores = {p.piece: p.score for p in proto.pieces}
    vocab = json.loads((src_dir / "vocab.json").read_text(encoding="utf-8"))
    by_id = sorted(vocab.items(), key=lambda kv: kv[1])
    assert [i for _, i in by_id] == list(range(len(by_id))), "vocab.json no es contiguo"
    pieces = [(p, scores.get(p, -100.0)) for p, _ in by_id]
    tok = Tokenizer(Unigram(pieces, unk_id=vocab["<unk>"], byte_fallback=False))
    tok.normalizer = normalizers.Sequence([
        normalizers.Precompiled(proto.normalizer_spec.precompiled_charsmap),
        normalizers.Replace(Regex(" {2,}"), " "),  # como remove_extra_whitespaces de sentencepiece
        normalizers.Strip(),
    ]) if proto.normalizer_spec.precompiled_charsmap else normalizers.NFKC()
    tok.pre_tokenizer = pre_tokenizers.Metaspace(replacement="▁", prepend_scheme="always")
    tok.decoder = decoders.Metaspace(replacement="▁", prepend_scheme="always")
    eos = vocab["</s>"]
    tok.post_processor = processors.TemplateProcessing(single="$A </s>", special_tokens=[("</s>", eos)])
    return tok


def sha256(p: Path) -> str:
    h = hashlib.sha256()
    with p.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main() -> None:
    from huggingface_hub import snapshot_download
    from optimum.exporters.onnx import main_export
    from optimum.onnxruntime import ORTModelForSeq2SeqLM, ORTQuantizer
    from optimum.onnxruntime.configuration import AutoQuantizationConfig
    from transformers import AutoTokenizer, MarianTokenizer

    out = Path(sys.argv[1])
    sentences = DEFAULT_SENTENCES
    if len(sys.argv) > 2:
        sentences = [l.strip() for l in Path(sys.argv[2]).read_text(encoding="utf-8").splitlines() if l.strip()]
    out.mkdir(parents=True, exist_ok=True)
    src = Path(snapshot_download(REPO, allow_patterns=["*.json", "*.spm"]))

    with tempfile.TemporaryDirectory() as tmp:
        fp32 = Path(tmp) / "fp32"
        main_export(REPO, output=fp32, task="text2text-generation-with-past")
        assert (fp32 / "decoder_model_merged.onnx").exists(), "optimum no generó el decodificador merged"
        cfg = AutoQuantizationConfig.avx2(is_static=False, per_channel=False)
        for name in ["encoder_model", "decoder_model_merged"]:
            q = Path(tmp) / f"q-{name}"
            ORTQuantizer.from_pretrained(fp32, file_name=f"{name}.onnx").quantize(save_dir=q, quantization_config=cfg)
            shutil.copy(q / f"{name}_quantized.onnx", out / f"{name}_int8.onnx")
        # Referencia: el modelo fp32 sin cuantizar, mismo procedimiento de generación.
        marian = MarianTokenizer.from_pretrained(REPO)
        ref = ORTModelForSeq2SeqLM.from_pretrained(fp32, use_merged=True)
        ref_out = translate(ref, marian, sentences)

    shutil.copy(src / "config.json", out / "config.json")
    (out / "LICENSE-modelo.txt").write_text(LICENSE, encoding="utf-8")
    tok = build_tokenizer(src)
    tok.save(str(out / "tokenizer.json"))

    # Comprobación 1: mismos ids que MarianTokenizer.
    same = sum(tok.encode(s).ids == marian(s)["input_ids"] for s in sentences)
    print(f"tokenizer OK {same}/{len(sentences)}" if same == len(sentences) else f"tokenizer DIFERENTE {same}/{len(sentences)}")
    for s in sentences:
        a, b = tok.encode(s).ids, marian(s)["input_ids"]
        if a != b:
            print("  ", s, "\n   ", a[:20], "\n   ", b[:20])
            break

    # Comprobación 2: el int8 merged traduce casi igual que el fp32.
    for f in ["config.json"]:
        shutil.copy(src / f, out / f)
    shutil.copy(src / "generation_config.json", out / "generation_config.json") if (src / "generation_config.json").exists() else None
    marian.save_pretrained(out / "_tok")
    for f in (out / "_tok").iterdir():
        shutil.copy(f, out / f.name) if not (out / f.name).exists() else None
    m = ORTModelForSeq2SeqLM.from_pretrained(out, encoder_file_name="encoder_model_int8.onnx",
                                             decoder_file_name="decoder_model_merged_int8.onnx", use_merged=True)
    got = translate(m, marian, sentences)
    equal = sum(a == b for a, b in zip(got, ref_out))
    print(f"traducción: {equal}/{len(sentences)} frases idénticas a fp32")
    for s, g in list(zip(sentences, got))[:3]:
        print("  EN:", s, "\n  ES:", g)
    # Solo se publican estos archivos (lo demás era para la comprobación).
    keep = {"encoder_model_int8.onnx", "decoder_model_merged_int8.onnx", "tokenizer.json", "config.json", "LICENSE-modelo.txt"}
    for f in list(out.iterdir()):
        if f.name not in keep:
            shutil.rmtree(f) if f.is_dir() else f.unlink()
    for f in sorted(out.iterdir()):
        print(f"{f.name}\t{f.stat().st_size}\t{sha256(f)}")


def translate(model, tok, sentences):
    out = []
    for i in range(0, len(sentences), 8):
        enc = tok(sentences[i:i + 8], return_tensors="pt", padding=True)
        gen = model.generate(**enc, num_beams=4, max_new_tokens=512)
        out += tok.batch_decode(gen, skip_special_tokens=True)
    return out


if __name__ == "__main__":
    main()
