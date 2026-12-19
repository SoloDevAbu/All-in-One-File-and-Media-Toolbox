import { describe, it, expect } from "vitest"
import {
  compatible,
  canCopyAudio,
  changeFormat,
  initial,
  estimate,
  duration,
  stamp,
  type Meta,
} from "./plan"
const media: Meta = {
  duration: 100,
  width: 640,
  height: 480,
  fps: 24,
  video: "h264",
  audio: ["aac"],
  subtitles: [],
  format: "mov",
  rate: 44100,
}
describe("media settings", () => {
  it("restricts stream copying and codec selection", () => {
    expect(compatible("mp4", media)).toBe(true)
    expect(compatible("webm", media)).toBe(false)
    expect(canCopyAudio("webm", "aac")).toBe(false)
    expect(canCopyAudio("webm", "opus")).toBe(true)
    expect(changeFormat("webm")).toMatchObject({
      video: "vp9",
      audio: "opus",
      subtitles: false,
    })
    expect(changeFormat("wav").audio).toBe("pcm_s16le")
  })
  it("estimates only known bitrates for selected time", () => {
    const edit = {
      ...initial("videoCompress"),
      bitrate: 872,
      start: 10,
      end: 50,
      speed: 2,
    }
    expect(duration(edit, media)).toBe(20)
    expect(estimate(edit, media, 120000)).toBe(2500000)
    expect(estimate({ ...edit, targetMb: 1 }, media, 120000)).toBe(1000000)
    expect(estimate(initial("gifCompress"), media, 120000)).toBeNull()
    expect(stamp(3599.999)).toBe("01:00:00.00")
  })
  it("sets tool specific defaults", () => {
    expect(initial("videoMute").audio).toBe("none")
    expect(initial("audioSplit").parts).toBe(2)
    expect(initial("audioNormalize").normalize).toBe(true)
    expect(initial("sequence")).toMatchObject({
      sequence: true,
      format: "gif",
      fps: 4,
    })
    expect(initial("gifVideo").format).toBe("mp4")
  })
})
