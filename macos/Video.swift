import AVFoundation
import CoreImage
import Foundation

struct Failure: Error, CustomStringConvertible {
    let description: String
    init(_ message: String) { description = message }
}

func asset(_ path: String) throws -> (AVURLAsset, AVAssetTrack) {
    let movie = AVURLAsset(url: URL(fileURLWithPath: path))
    guard let track = movie.tracks(withMediaType: .video).first, track.isDecodable else {
        throw Failure("No video track supported by macOS")
    }
    return (movie, track)
}

func decode(_ args: [String]) throws {
    let (movie, track) = try asset(args[2])
    let origin = pictureStart(track)
    let duration = (track.timeRange.end - origin).seconds
    guard duration.isFinite, duration > 0 else { throw Failure("Invalid video duration") }
    if args[1] == "probe" {
        print(track.nominalFrameRate, duration, track.naturalSize.width, track.naturalSize.height, origin.seconds)
        return
    }
    guard let fps = Int32(args[3]), (1...120).contains(fps),
          let first = Int64(args[4]), (0...120_000_000_000).contains(first),
          let count = Int(args[5]), (1...36000).contains(count) else {
        throw Failure("Invalid video range")
    }
    let transform = track.preferredTransform
    let bounds = CGRect(origin: .zero, size: track.naturalSize).applying(transform)
    guard bounds.width.isFinite, bounds.height.isFinite, bounds.width > 0, bounds.height > 0,
          bounds.width * bounds.height <= 200_000_000 else { throw Failure("Invalid movie size") }
    let width = Int(args[6]) ?? Int(bounds.width.rounded())
    let height = Int(args[7]) ?? Int(bounds.height.rounded())
    guard width > 0, height > 0, width <= 200_000_000 / height else {
        throw Failure("Invalid video dimensions")
    }
    let reader = try AVAssetReader(asset: movie)
    let output = AVAssetReaderTrackOutput(track: track, outputSettings: [
        kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA
    ])
    output.alwaysCopiesSampleData = false
    reader.add(output)
    let seek = max(0, Double(first) / Double(fps) - 1)
    reader.timeRange = CMTimeRange(start: origin + CMTime(seconds: seek, preferredTimescale: 60000),
                                   end: track.timeRange.end)
    guard reader.startReading() else { throw reader.error ?? Failure("Cannot start decoding") }
    let context = CIContext(options: [.cacheIntermediates: false, .outputPremultiplied: false])
    let space = CGColorSpace(name: CGColorSpace.sRGB)!
    let canvas = CGRect(x: 0, y: 0, width: width, height: height)
    let poster = args[1] == "poster"
    var bytes = poster ? Data() : Data(count: width * height * 4)
    var cursor = PictureCursor(output)
    for index in 0..<count {
        try autoreleasepool {
            let time = origin + CMTime(value: first + Int64(index), timescale: fps)
            guard time < track.timeRange.end, let buffer = cursor.picture(at: time)?.imageBuffer,
                  reader.status != .failed else {
                throw reader.error ?? Failure("Video ended before the requested frame")
            }
            let input = CIImage(cvPixelBuffer: buffer)
            let flip = CGAffineTransform(scaleX: 1, y: -1)
            let oriented = input.transformed(by: flip.concatenating(transform).concatenating(flip))
            let rect = oriented.extent
            let scale = min(canvas.width / rect.width, canvas.height / rect.height)
            let fit = CGAffineTransform(translationX: -rect.midX, y: -rect.midY)
                .concatenating(CGAffineTransform(scaleX: scale, y: scale))
                .concatenating(CGAffineTransform(translationX: canvas.midX, y: canvas.midY))
            let image = oriented.transformed(by: fit).cropped(to: canvas)
            if poster {
                guard let data = context.pngRepresentation(of: image, format: .RGBA8, colorSpace: space)
                else { throw Failure("Cannot create poster") }
                try FileHandle.standardOutput.write(contentsOf: data)
            } else {
                bytes.withUnsafeMutableBytes { ptr in
                    context.render(image, toBitmap: ptr.baseAddress!, rowBytes: width * 4,
                                   bounds: canvas, format: .RGBA8, colorSpace: space)
                }
                try FileHandle.standardOutput.write(contentsOf: bytes)
            }
        }
    }
}

func videoBuffer(_ rgba: [UInt8], w: Int, h: Int, width: Int, height: Int) throws -> CVPixelBuffer {
    var buffer: CVPixelBuffer?
    let status = CVPixelBufferCreate(nil, width, height, kCVPixelFormatType_32BGRA, nil, &buffer)
    guard status == kCVReturnSuccess, let pixel = buffer else {
        throw Failure("Cannot allocate video buffer (\(status))")
    }
    guard CVPixelBufferLockBaseAddress(pixel, []) == kCVReturnSuccess else {
        throw Failure("Cannot lock video buffer")
    }
    defer { CVPixelBufferUnlockBaseAddress(pixel, []) }
    guard let address = CVPixelBufferGetBaseAddress(pixel) else {
        throw Failure("Cannot write video frame")
    }
    let base = address.assumingMemoryBound(to: UInt8.self)
    let stride = CVPixelBufferGetBytesPerRow(pixel)
    for y in 0..<height {
        let row = base + y * stride
        for x in 0..<width {
            let i = (min(y,h-1) * w + min(x,w-1)) * 4
            row[4*x] = rgba[i+2]
            row[4*x+1] = rgba[i+1]
            row[4*x+2] = rgba[i]
            row[4*x+3] = rgba[i+3]
        }
    }
    CVBufferSetAttachment(pixel, kCVImageBufferColorPrimariesKey, kCVImageBufferColorPrimaries_ITU_R_709_2, .shouldPropagate)
    CVBufferSetAttachment(pixel, kCVImageBufferTransferFunctionKey, kCVImageBufferTransferFunction_sRGB, .shouldPropagate)
    CVBufferSetAttachment(pixel, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, .shouldPropagate)
    return pixel
}

func encode(_ args: [String]) throws {
    let pro = args[1] == "prores"
    guard let w = Int(args[3]), let h = Int(args[4]), w > 0, h > 0, w <= 200_000_000 / h,
          let fps = Int32(args[5]), (1...120).contains(fps),
          let frames = Int(args[6]), (1...36000).contains(frames),
          let first = Int64(args[7]), (0...120_000_000_000).contains(first) else {
        throw Failure("Invalid export dimensions or timing")
    }
    let width = pro ? w : w + w % 2, height = pro ? h : h + h % 2
    let writer = try AVAssetWriter(outputURL: URL(fileURLWithPath: args[2]), fileType: pro ? .mov : .mp4)
    var settings: [String: Any] = [AVVideoCodecKey: pro ? AVVideoCodecType.proRes4444 : .h264,
                                    AVVideoWidthKey: width, AVVideoHeightKey: height]
    let transfer: String
    if #available(macOS 15.0, *) {
        transfer = AVVideoTransferFunction_IEC_sRGB
    } else {
        transfer = AVVideoTransferFunction_ITU_R_709_2
    }
    settings[AVVideoColorPropertiesKey] = [
        AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2,
        AVVideoTransferFunctionKey: transfer,
        AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2
    ]
    if !pro {
        settings[AVVideoCompressionPropertiesKey] = [
            AVVideoAverageBitRateKey: min(120_000_000, max(2_000_000, width * height * Int(fps) / 2)),
            AVVideoExpectedSourceFrameRateKey: Int(fps)
        ]
    }
    let input = AVAssetWriterInput(mediaType: .video, outputSettings: settings)
    let adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: input, sourcePixelBufferAttributes: nil)
    guard writer.canAdd(input) else { throw Failure("Video encoder unavailable") }
    writer.add(input)
    var start = CMTime(value: first, timescale: fps)
    let duration = CMTime(value: Int64(frames), timescale: fps)
    var audio: (AVAssetReader, AVAssetReaderTrackOutput, AVAssetWriterInput)?
    if args.count == 9 {
        let (movie, video) = try asset(args[8])
        start = pictureStart(video) + start
        if let track = movie.tracks(withMediaType: .audio).first {
            let reader = try AVAssetReader(asset: movie)
            reader.timeRange = CMTimeRange(start: start, duration: duration)
            let samples = AVAssetReaderTrackOutput(track: track, outputSettings: [AVFormatIDKey: kAudioFormatLinearPCM])
            reader.add(samples)
            let sound = AVAssetWriterInput(mediaType: .audio, outputSettings: [
                AVFormatIDKey: kAudioFormatMPEG4AAC, AVSampleRateKey: 48000, AVNumberOfChannelsKey: 2,
                AVEncoderBitRateKey: 192000
            ])
            guard writer.canAdd(sound) else { throw Failure("Audio encoder unavailable") }
            writer.add(sound)
            guard reader.startReading() else { throw reader.error ?? Failure("Cannot read audio") }
            audio = (reader, samples, sound)
        }
    }
    guard writer.startWriting() else { throw writer.error ?? Failure("Cannot start recording") }
    writer.startSession(atSourceTime: start)
    var frame = 0
    var lastProgress = ProcessInfo.processInfo.systemUptime
    var rgba = [UInt8](repeating: 0, count: w * h * 4)
    while frame < frames || audio != nil {
        var progress = false
        try autoreleasepool {
            if let (reader, samples, sound) = audio, sound.isReadyForMoreMediaData {
                if let sample = samples.copyNextSampleBuffer() {
                    guard sound.append(sample) else { throw writer.error ?? Failure("Audio encoding failed") }
                } else {
                    if reader.status == .failed { throw reader.error ?? Failure("Audio decoding failed") }
                    sound.markAsFinished()
                    audio = nil
                }
                progress = true
            }
            if frame < frames && input.isReadyForMoreMediaData {
                let bytesRead = rgba.withUnsafeMutableBytes { bytes in
                    fread(bytes.baseAddress!, 1, bytes.count, stdin)
                }
                guard bytesRead == rgba.count else { throw Failure("Incomplete video frame") }
                let pixel = try videoBuffer(rgba, w: w, h: h, width: width, height: height)
                let time = start + CMTime(value: Int64(frame), timescale: fps)
                guard adaptor.append(pixel, withPresentationTime: time) else {
                    throw writer.error ?? Failure("Video encoding failed")
                }
                frame += 1
                if frame == frames { input.markAsFinished() }
                progress = true
            }
        }
        if progress {
            lastProgress = ProcessInfo.processInfo.systemUptime
        } else {
            guard writer.status == .writing, ProcessInfo.processInfo.systemUptime - lastProgress < 30 else {
                throw writer.error ?? Failure("Video encoder stalled")
            }
            usleep(1000)
        }
    }
    writer.endSession(atSourceTime: start + duration)
    let done = DispatchSemaphore(value: 0)
    writer.finishWriting { done.signal() }
    guard done.wait(timeout: .now() + 60) == .success else {
        throw writer.error ?? Failure("Movie finalization timed out")
    }
    guard writer.status == .completed else { throw writer.error ?? Failure("Cannot finish movie") }
}

@main
enum HalfgrainVideo {
    static func main() {
        do {
            let args = CommandLine.arguments
            switch (args.dropFirst().first, args.count) {
            case ("probe", 3), ("poster", 8), ("read", 8): try decode(args)
            case ("mp4", 8...9), ("prores", 8...9): try encode(args)
            default: throw Failure("Invalid video request")
            }
        } catch {
            fputs("\(error)\n", stderr)
            exit(1)
        }
    }
}
