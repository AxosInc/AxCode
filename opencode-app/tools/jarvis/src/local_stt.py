import json
import sys


def read_audio(path, target_rate=16000):
    import numpy as np
    import wave

    with wave.open(path, "rb") as handle:
        channels = handle.getnchannels()
        sample_rate = handle.getframerate()
        width = handle.getsampwidth()
        frames = handle.readframes(handle.getnframes())
    if width == 2:
        data = np.frombuffer(frames, dtype=np.int16).astype(np.float32) / 32768.0
    elif width == 1:
        data = (np.frombuffer(frames, dtype=np.uint8).astype(np.float32) - 128.0) / 128.0
    else:
        raise ValueError("Unsupported WAV sample width: " + str(width))
    if channels > 1:
        data = data.reshape(-1, channels).mean(axis=1)
    if sample_rate != target_rate and len(data) > 1:
        target_len = max(1, int(round(len(data) * target_rate / sample_rate)))
        old_x = np.linspace(0.0, 1.0, num=len(data), endpoint=False)
        new_x = np.linspace(0.0, 1.0, num=target_len, endpoint=False)
        data = np.interp(new_x, old_x, data).astype(np.float32)
    return data


def language_code(culture):
    text = str(culture or "").strip().lower()
    if not text:
        return None
    return text.split("-")[0] or None


def faster_whisper_common(req):
    from faster_whisper import WhisperModel

    model_name = req.get("model") or "tiny.en"
    device = str(req.get("device") or "auto").lower()
    if device in ("directml", "dml"):
        device = "cpu"
    if device not in ("auto", "cpu", "cuda"):
        device = "auto"
    compute_type = req.get("computeType") or ("float16" if device == "cuda" else "int8")
    model = WhisperModel(
        model_name,
        device=device,
        compute_type=compute_type,
        download_root=req.get("downloadRoot") or None,
    )
    return model


def moonshine_model(req):
    from moonshine_onnx import MoonshineOnnxModel, load_tokenizer

    model_name = req.get("model") or "moonshine/tiny"
    if "/" not in model_name:
        model_name = "moonshine/" + model_name
    precision = req.get("precision") or "quantized"
    try:
        model = MoonshineOnnxModel(model_name=model_name, model_precision=precision)
    except Exception:
        if precision == "quantized":
            model = MoonshineOnnxModel(model_name=model_name, model_precision="float")
        else:
            raise
    return model, load_tokenizer()


def run(req):
    action = req.get("action") or "transcribe"
    engine = req.get("engine")
    if engine == "faster-whisper":
        model = faster_whisper_common(req)
        if action in ("prepare", "check"):
            return {"ok": True, "engine": engine, "model": req.get("model") or "tiny.en"}
        wav_path = req.get("wavPath")
        if not wav_path:
            raise ValueError("No WAV path supplied.")
        # Decode the WAV with the standard library: faster-whisper 1.2.x calls
        # av.open(metadata_errors=...), which newer PyAV releases no longer accept.
        audio = read_audio(wav_path, 16000)
        segments, info = model.transcribe(
            audio,
            language=language_code(req.get("culture")),
            beam_size=5,
            vad_filter=False,
        )
        text = "".join(segment.text for segment in segments).strip()
        return {"ok": True, "engine": engine, "text": text, "language": getattr(info, "language", None)}

    if engine == "moonshine":
        model, tokenizer = moonshine_model(req)
        if action in ("prepare", "check"):
            return {"ok": True, "engine": engine, "model": req.get("model") or "moonshine/tiny"}
        wav_path = req.get("wavPath")
        if not wav_path:
            raise ValueError("No WAV path supplied.")
        import numpy as np

        audio = read_audio(wav_path, 16000)
        if len(audio) < 1600:
            audio = np.pad(audio, (0, 1600 - len(audio)))
        if len(audio) > 16000 * 63:
            audio = audio[: 16000 * 63]
        tokens = model.generate(audio[None, :].astype(np.float32))
        decoded = tokenizer.decode_batch(tokens)
        text = (decoded[0] if decoded else "").strip()
        return {"ok": True, "engine": engine, "text": text}

    raise ValueError("Unknown local STT engine: " + str(engine))


def main():
    try:
        req = json.load(sys.stdin)
        result = run(req)
        print(json.dumps(result, ensure_ascii=False))
    except Exception as error:
        print(json.dumps({"ok": False, "error": str(error)}, ensure_ascii=False))
        sys.exit(1)


if __name__ == "__main__":
    main()
