import AVFoundation
import Foundation
import Speech

// Unbuffered stdout JSON-line emitter matching Omega's voice sidecar protocol.
private let writeLock = NSLock()

func emit(_ obj: [String: Any]) {
    writeLock.lock()
    defer { writeLock.unlock() }
    guard let data = try? JSONSerialization.data(withJSONObject: obj, options: []),
          let line = String(data: data, encoding: .utf8)
    else { return }
    if let bytes = (line + "\n").data(using: .utf8) {
        FileHandle.standardOutput.write(bytes)
    }
}

final class MacSpeechSession: @unchecked Sendable {
    private let stateQueue = DispatchQueue(label: "app.omegaagent.speech.state")
    private let recognizer: SFSpeechRecognizer
    private let deviceLabel: String

    private var audioEngine: AVAudioEngine?
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var task: SFSpeechRecognitionTask?

    private var isListening = false
    private var currentSid = ""
    private var lastPartial = ""
    private var emittedFinalForTask = false
    private var generation: UInt64 = 0

    init?(localeId: String) {
        guard let rec = SFSpeechRecognizer(locale: Locale(identifier: localeId))
            ?? SFSpeechRecognizer()
        else {
            return nil
        }
        self.recognizer = rec
        self.deviceLabel = rec.supportsOnDeviceRecognition ? "apple-on-device" : "apple-speech"
    }

    var device: String { deviceLabel }

    private func ensurePermissions(completion: @escaping @Sendable (String?) -> Void) {
        let speechStatus = SFSpeechRecognizer.authorizationStatus()
        let proceedAudio: @Sendable () -> Void = {
            switch AVCaptureDevice.authorizationStatus(for: .audio) {
            case .authorized:
                completion(nil)
            case .notDetermined:
                AVCaptureDevice.requestAccess(for: .audio) { granted in
                    if granted {
                        completion(nil)
                    } else {
                        completion("Microphone access denied. Enable Omega Agent in System Settings > Privacy & Security > Microphone.")
                    }
                }
            case .denied, .restricted:
                completion("Microphone access denied. Enable Omega Agent in System Settings > Privacy & Security > Microphone.")
            @unknown default:
                completion("Microphone access unavailable.")
            }
        }

        switch speechStatus {
        case .authorized:
            proceedAudio()
        case .notDetermined:
            SFSpeechRecognizer.requestAuthorization { status in
                if status == .authorized {
                    proceedAudio()
                } else {
                    completion("Speech Recognition permission denied. Enable Omega Agent in System Settings > Privacy & Security > Speech Recognition.")
                }
            }
        case .denied, .restricted:
            completion("Speech Recognition permission denied. Enable Omega Agent in System Settings > Privacy & Security > Speech Recognition.")
        @unknown default:
            completion("Speech Recognition permission unavailable.")
        }
    }

    func start(sid: String) {
        stateQueue.async { [weak self] in
            guard let self else { return }
            if self.isListening {
                self.teardownLocked(emitFinalFallback: false)
            }
            self.currentSid = sid
            self.lastPartial = ""
            self.emittedFinalForTask = false
            self.generation &+= 1
            let gen = self.generation

            guard self.recognizer.isAvailable else {
                emit([
                    "type": "state",
                    "state": "error",
                    "sid": sid,
                    "engine": "macos",
                    "detail": "macOS Speech Recognizer is currently unavailable.",
                ])
                return
            }

            self.ensurePermissions { [weak self] errMsg in
                guard let self else { return }
                self.stateQueue.async {
                    guard self.generation == gen else { return }
                    if let msg = errMsg {
                        self.isListening = false
                        emit([
                            "type": "state",
                            "state": "error",
                            "sid": sid,
                            "engine": "macos",
                            "detail": msg,
                        ])
                    } else {
                        self.beginRecognitionLocked(sid: sid, gen: gen, emitListening: true)
                    }
                }
            }
        }
    }

    private func beginRecognitionLocked(sid: String, gen: UInt64, emitListening: Bool) {
        let engine = AVAudioEngine()
        let inputNode = engine.inputNode
        let format = inputNode.outputFormat(forBus: 0)
        guard format.sampleRate > 0, format.channelCount > 0 else {
            self.isListening = false
            emit([
                "type": "state",
                "state": "error",
                "sid": sid,
                "engine": "macos",
                "detail": "No active microphone input format found.",
            ])
            return
        }

        let req = SFSpeechAudioBufferRecognitionRequest()
        req.shouldReportPartialResults = true
        if #available(macOS 13.0, *) {
            req.addsPunctuation = true
        }
        if self.recognizer.supportsOnDeviceRecognition {
            req.requiresOnDeviceRecognition = true
        }

        inputNode.removeTap(onBus: 0)
        inputNode.installTap(onBus: 0, bufferSize: 1024, format: format) { buffer, _ in
            req.append(buffer)
        }

        do {
            engine.prepare()
            try engine.start()
        } catch {
            inputNode.removeTap(onBus: 0)
            self.isListening = false
            emit([
                "type": "state",
                "state": "error",
                "sid": sid,
                "engine": "macos",
                "detail": "Microphone start failed: \(error.localizedDescription)",
            ])
            return
        }

        self.audioEngine = engine
        self.request = req
        self.isListening = true
        self.lastPartial = ""
        self.emittedFinalForTask = false

        self.task = self.recognizer.recognitionTask(with: req) { [weak self] result, error in
            guard let self else { return }
            self.stateQueue.async {
                guard self.generation == gen else { return }

                if let result {
                    let txt = result.bestTranscription.formattedString.trimmingCharacters(in: .whitespacesAndNewlines)
                    if result.isFinal {
                        if !txt.isEmpty && !self.emittedFinalForTask {
                            self.emittedFinalForTask = true
                            self.lastPartial = ""
                            emit([
                                "type": "final",
                                "sid": sid,
                                "text": txt,
                                "engine": "macos",
                            ])
                        }
                        if self.isListening {
                            // Apple finalized an utterance; roll cleanly into a fresh task for continuous dictation.
                            self.teardownLocked(emitFinalFallback: false)
                            self.generation &+= 1
                            let nextGen = self.generation
                            self.beginRecognitionLocked(sid: sid, gen: nextGen, emitListening: false)
                        }
                        return
                    } else if !txt.isEmpty && txt != self.lastPartial && self.isListening {
                        self.lastPartial = txt
                        emit([
                            "type": "partial",
                            "sid": sid,
                            "text": txt,
                            "engine": "macos",
                        ])
                    }
                }

                if let error {
                    // Ignore expected cancellation/no-speech errors after user stopped.
                    if !self.isListening {
                        return
                    }
                    let nsErr = error as NSError
                    // Common benign end-of-utterance / no-speech codes (1110 = no speech detected, 203/216 = canceled)
                    if nsErr.code == 1110 || nsErr.code == 216 || nsErr.code == 203 {
                        self.teardownLocked(emitFinalFallback: true)
                        self.generation &+= 1
                        let nextGen = self.generation
                        self.beginRecognitionLocked(sid: sid, gen: nextGen, emitListening: false)
                        return
                    }
                    self.isListening = false
                    self.teardownLocked(emitFinalFallback: true)
                    emit([
                        "type": "state",
                        "state": "error",
                        "sid": sid,
                        "engine": "macos",
                        "detail": error.localizedDescription,
                    ])
                }
            }
        }

        if emitListening {
            emit([
                "type": "state",
                "state": "listening",
                "sid": sid,
                "engine": "macos",
                "device": self.deviceLabel,
            ])
        }
    }

    private func teardownLocked(emitFinalFallback: Bool) {
        if let engine = self.audioEngine {
            engine.inputNode.removeTap(onBus: 0)
            engine.stop()
            self.audioEngine = nil
        }
        if let req = self.request {
            req.endAudio()
            self.request = nil
        }
        if emitFinalFallback && !self.emittedFinalForTask && !self.lastPartial.isEmpty {
            self.emittedFinalForTask = true
            let txt = self.lastPartial
            self.lastPartial = ""
            emit([
                "type": "final",
                "sid": self.currentSid,
                "text": txt,
                "engine": "macos",
            ])
        }
        if let t = self.task {
            t.cancel()
            self.task = nil
        }
    }

    func stop() {
        stateQueue.async { [weak self] in
            guard let self else { return }
            let sid = self.currentSid
            let wasListening = self.isListening
            self.isListening = false
            self.generation &+= 1
            if wasListening {
                self.teardownLocked(emitFinalFallback: true)
            }
            emit([
                "type": "state",
                "state": "idle",
                "sid": sid,
                "engine": "macos",
                "device": self.deviceLabel,
            ])
        }
    }

    func shutdown() {
        let sem = DispatchSemaphore(value: 0)
        stateQueue.async { [weak self] in
            guard let self else {
                sem.signal()
                return
            }
            self.isListening = false
            self.generation &+= 1
            self.teardownLocked(emitFinalFallback: false)
            sem.signal()
        }
        _ = sem.wait(timeout: .now() + 1.0)
    }
}

let localeId = ProcessInfo.processInfo.environment["OMEGA_SPEECH_LOCALE"] ?? "en-US"
guard let session = MacSpeechSession(localeId: localeId) else {
    emit([
        "type": "state",
        "state": "error",
        "engine": "macos",
        "detail": "Could not initialize macOS SFSpeechRecognizer for locale \(localeId).",
    ])
    exit(1)
}

emit([
    "type": "ready",
    "engine": "macos",
    "device": session.device,
])

DispatchQueue.global(qos: .userInitiated).async {
    while let raw = readLine(strippingNewline: true) {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty { continue }
        guard let data = trimmed.data(using: .utf8),
              let msg = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let cmd = msg["cmd"] as? String
        else { continue }

        switch cmd {
        case "start":
            let sid = (msg["sid"] as? String) ?? ""
            session.start(sid: sid)
        case "stop":
            session.stop()
        case "quit":
            session.shutdown()
            exit(0)
        default:
            break
        }
    }
    session.shutdown()
    exit(0)
}

RunLoop.main.run()
