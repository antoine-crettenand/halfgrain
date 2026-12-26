import AVFoundation

// Inspect the delayed fixture in presentation order without needing a decoder.
// The full integration test checks the actual pixels and encoded audio.
@main
enum VideoTimingTest {
    static func main() throws {
        let movie = AVURLAsset(url: URL(fileURLWithPath: CommandLine.arguments[1]))
        guard let track = movie.tracks(withMediaType: .video).first else {
            fputs("Missing native video track\n", stderr)
            exit(1)
        }
        let origin = pictureStart(track)
        precondition(origin == CMTime(value: 5, timescale: 10))
        let reader = try AVAssetReader(asset: movie)
        let output = AVAssetReaderTrackOutput(track: track, outputSettings: nil)
        reader.add(output)
        reader.timeRange = CMTimeRange(start: origin, end: track.timeRange.end)
        guard reader.startReading() else {
            fputs("Cannot read video samples\n", stderr)
            exit(1)
        }
        var cursor = PictureCursor(output)
        for index in 0..<10 {
            let time = origin + CMTime(value: Int64(index), timescale: 10)
            let sample = cursor.picture(at: time)
            guard sample?.outputPresentationTimeStamp == time else {
                fputs("Incorrect native frame at \(time.seconds) seconds\n", stderr)
                exit(1)
            }
        }
    }
}
