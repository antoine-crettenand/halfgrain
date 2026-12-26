import AVFoundation

// An edit list can insert empty time before the first actual picture.
func pictureStart(_ track: AVAssetTrack) -> CMTime {
    track.segments.first(where: { !$0.isEmpty })?.timeMapping.target.start ?? track.timeRange.start
}

struct PictureCursor {
    private let output: AVAssetReaderTrackOutput
    private var current: CMSampleBuffer?
    private var next: CMSampleBuffer?

    init(_ output: AVAssetReaderTrackOutput) {
        self.output = output
    }

    mutating func picture(at time: CMTime) -> CMSampleBuffer? {
        // The output timestamp includes the track's edit list. Raw sample
        // timestamps can still start at zero on a delayed video track.
        while let sample = next ?? output.copyNextSampleBuffer() {
            next = nil
            guard sample.numSamples > 0 else { continue }
            if sample.outputPresentationTimeStamp > time {
                next = sample
                break
            }
            current = sample
        }
        return current ?? next
    }
}
