import { useEffect, useRef } from 'react'
import lottie from 'lottie-web/build/player/lottie_light'

export type Pose = 'idle' | 'attentive' | 'nudge' | 'insist' | 'celebrate' | 'sleepy' | 'dragging'

const colors = [[1,.77,.39], [.74,.58,1], [.53,.89,.83], [1,.59,.74]]
const still = <T,>(value: T) => ({ a: 0, k: value })
const ease = { i: { x: .5, y: 1 }, o: { x: .2, y: 0 } }

function confetti() {
  return {
    v: '5.12.2', fr: 60, ip: 0, op: 65, w: 228, h: 166, nm: 'Confetti',
    layers: Array.from({ length: 12 }, (_, index) => {
      const angle = Math.PI * (1 + index / 11)
      const x = 114 + Math.cos(angle) * (63 + index % 3 * 9)
      const y = 121 + Math.sin(angle) * (75 + index % 4 * 8)
      return {
        ty: 4, ind: index + 1, ip: 0, op: 65, st: 0, sr: 1, nm: 'Confetti piece',
        ks: {
          a: still([0, 0, 0]), s: still([100, 100, 100]),
          p: { a: 1, k: [
            { t: 0, s: [114, 115, 0], ...ease },
            { t: 27, s: [x, y, 0], ...ease },
            { t: 64, s: [x + (x - 114) * .2, y + 50, 0] },
          ] },
          o: { a: 1, k: [{ t: 0, s: [100], ...ease }, { t: 34, s: [100], ...ease }, { t: 64, s: [0] }] },
          r: { a: 1, k: [{ t: 0, s: [0], ...ease }, { t: 64, s: [index % 2 ? 160 : -160] }] },
        },
        shapes: [
          { ty: 'rc', p: still([0, 0]), s: still([5, 9]), r: still(2), d: 1 },
          { ty: 'fl', c: still(colors[index % colors.length]), o: still(100), r: 1 },
        ],
      }
    }),
  }
}

export function Confetti() {
  const container = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!container.current) return
    const animation = lottie.loadAnimation({
      container: container.current, renderer: 'svg', loop: false, autoplay: true, animationData: confetti(),
    })
    return () => animation.destroy()
  }, [])
  return <div className="confetti" ref={container} aria-hidden="true" />
}

export function Character({ pose }: { pose: Pose }) {
  const smiling = pose === 'celebrate' || pose === 'attentive'
  return <svg className="pet-art" viewBox="0 0 120 108" aria-hidden="true">
    <defs>
      <radialGradient id="coat" cx="40%" cy="22%" r="80%">
        <stop stopColor="#eadfff"/><stop offset=".49" stopColor="#ae8df5"/><stop offset="1" stopColor="#7552c5"/>
      </radialGradient>
      <linearGradient id="fin" x2="1" y2="1">
        <stop stopColor="#e4d7ff"/><stop offset="1" stopColor="#8c69db"/>
      </linearGradient>
      <radialGradient id="blush">
        <stop stopColor="#f798bb" stopOpacity=".75"/><stop offset="1" stopColor="#f798bb" stopOpacity="0"/>
      </radialGradient>
    </defs>
    <path className="fin left" d="M24 69C13 69 7 63 10 57c3-6 13-5 19 1" fill="url(#fin)" stroke="#8c67d5" strokeWidth="1.4"/>
    <path className="fin right" d="M96 69c11 0 17-6 14-12-3-6-13-5-19 1" fill="url(#fin)" stroke="#8c67d5" strokeWidth="1.4"/>
    <path d="M19 61C19 32 38 18 58 17s43 14 44 42c1 24-14 38-42 39S18 85 19 61Z" fill="url(#coat)" stroke="#8962d1" strokeWidth="1.5"/>
    <path d="M53 19c4-6 3-11 0-14 8 0 14 6 13 14" fill="url(#fin)" stroke="#9a76e4" strokeWidth="1.3" strokeLinejoin="round"/>
    <path d="M30 46c5-13 19-21 32-20" fill="none" stroke="#fff" strokeOpacity=".42" strokeWidth="3.3" strokeLinecap="round"/>
    <ellipse cx="38" cy="68" rx="13" ry="9" fill="url(#blush)" />
    <ellipse cx="83" cy="68" rx="13" ry="9" fill="url(#blush)" />
    <g className="face" fill="#2e2149">
      {pose === 'sleepy' || smiling ? <path d={pose === 'sleepy' ? 'M38 57q6 6 12 0m20 0q6 6 12 0' : 'M38 59q6-8 12 0m20 0q6-8 12 0'} fill="none" stroke="#2e2149" strokeWidth="2.8" strokeLinecap="round"/> :
        <g className="eyes"><ellipse cx="44" cy="55" rx="4.5" ry="6"/><ellipse cx="76" cy="55" rx="4.5" ry="6"/>
          <circle cx="45.5" cy="53" r="1.3" fill="#fff"/><circle cx="77.5" cy="53" r="1.3" fill="#fff"/>
        </g>}
      {pose === 'celebrate' || pose === 'nudge' ? <path d="M55 62h10c0 10-10 10-10 0Z"/> :
        <path d="M55 63q5 6 10 0" fill="none" stroke="#2e2149" strokeWidth="2" strokeLinecap="round"/>}
    </g>
  </svg>
}
