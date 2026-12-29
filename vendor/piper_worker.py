"""Persistent local Portuguese speech synthesizer; one JSON request per line."""
import json
import sys
import wave

from piper_tts import PiperVoice

sys.stdin.reconfigure(encoding="utf-8")
sys.stdout.reconfigure(encoding="utf-8")
voice = PiperVoice.load(sys.argv[1])
print(json.dumps({"ready": True}), flush=True)
for line in sys.stdin:
    try:
        request = json.loads(line)
        with wave.open(request["path"], "wb") as wav:
            voice.synthesize_wav(request["text"], wav)
        print(json.dumps({"ok": True}), flush=True)
    except Exception as exc:
        print(json.dumps({"error": str(exc)}), flush=True)
