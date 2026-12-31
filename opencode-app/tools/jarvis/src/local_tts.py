import json
import sys
import wave


def write_wav(path, samples, sample_rate):
    import numpy as np
    clipped = np.clip(samples, -1.0, 1.0)
    pcm = (clipped * 32767.0).astype(np.int16)
    with wave.open(path, "wb") as handle:
        handle.setnchannels(1)
        handle.setsampwidth(2)
        handle.setframerate(int(sample_rate))
        handle.writeframes(pcm.tobytes())


def kokoro_lang(voice):
    prefix = (voice or "af_sarah")[:1].lower()
    return {
        "a": "en-us",
        "b": "en-gb",
        "e": "es",
        "f": "fr",
        "h": "hi",
        "i": "it",
        "j": "ja",
        "p": "pt-br",
        "z": "zh",
    }.get(prefix, "en-us")


def synthesize(req):
    engine = req.get("engine")
    text = str(req.get("text") or "").strip()
    out_file = req.get("outFile")
    if not text:
        raise ValueError("No text to synthesize.")
    if not out_file:
        raise ValueError("No output file requested.")
    speed = float(req.get("speed") or 1.0)
    speed = max(0.5, min(2.0, speed))

    if engine == "kokoro":
        from kokoro_onnx import Kokoro

        kokoro = Kokoro(req["modelPath"], req["voicesPath"])
        voice = req.get("voice") or "af_sarah"
        samples, sample_rate = kokoro.create(text, voice=voice, speed=speed, lang=kokoro_lang(voice))
        write_wav(out_file, samples, sample_rate)
        return {"ok": True, "engine": engine, "outFile": out_file, "voice": voice, "sampleRate": int(sample_rate)}

    if engine == "piper":
        from piper_tts import PiperVoice, SynthesisConfig

        use_cuda = str(req.get("device") or "").lower() in ("cuda", "gpu")
        try:
            voice = PiperVoice.load(req["modelPath"], use_cuda=use_cuda)
        except TypeError:
            voice = PiperVoice.load(req["modelPath"])
        config = SynthesisConfig(length_scale=1.0 / speed)
        with wave.open(out_file, "wb") as wav_file:
            try:
                voice.synthesize_wav(text, wav_file, syn_config=config)
            except TypeError:
                voice.synthesize_wav(text, wav_file)
        return {"ok": True, "engine": engine, "outFile": out_file, "voice": req.get("voice") or ""}

    if engine == "check":
        return {"ok": True, "engine": engine}

    raise ValueError("Unknown local TTS engine: " + str(engine))


def main():
    try:
        req = json.load(sys.stdin)
        result = synthesize(req)
        print(json.dumps(result, ensure_ascii=False))
    except Exception as error:
        print(json.dumps({"ok": False, "error": str(error)}, ensure_ascii=False))
        sys.exit(1)


if __name__ == "__main__":
    main()
