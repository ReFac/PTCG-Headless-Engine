"""Render the three original desktop music loops with numpy and ffmpeg."""
from pathlib import Path
import subprocess
import numpy as np

ROOT = Path(__file__).resolve().parents[1] / 'mods' / 'bgm'
ROOT.mkdir(parents=True, exist_ok=True)
RATE = 44100
TAU = 2*np.pi
# Root, third, fifth, ninth / seventh. Use close inversions for the pad.
chords = [
    [(43,59,62,69),(38,57,62,66),(40,55,62,66),(36,55,59,64)],
    [(38,53,60,64),(34,53,57,62),(41,57,60,67),(36,55,60,64)],
    [(33,52,55,60),(41,52,57,60),(36,52,55,62),(43,50,55,59)],
]
for style,(name,bpm,lead) in enumerate([
    ('Glass Harbor',86,[1,3,2,1,2,3,2,3]),
    ('Afterburn',124,[2,1,2,3,1,3,2,1]),
    ('Night Market',102,[3,2,1,2,3,2,3,1]),
]):
    rng = np.random.default_rng(730+style)
    beat = 60/bpm
    size = round(beat*64*RATE)
    out = np.zeros(size)
    def note(at, length, midi=0, gain=.1, voice='bell'):
        n = int(RATE*beat*length)
        idx = (np.arange(n)+round(at*beat*RATE))%size
        t = np.arange(n)/RATE
        u = np.arange(n)/n
        p = 440*2**((midi-69)/12)*TAU*t
        env = np.minimum(1,t*100)*(1-u)**2
        if voice=='pad':
            y = (.55*np.sin(p)+.35*np.sin(1.002*p)+.1*np.sin(2*p)) * np.sin(np.pi*u)**1.5
        elif voice=='kick':
            y = np.sin(TAU*(47*t+2.6*(1-np.exp(-42*t)))) * np.exp(-13*t)*(1-u)
        elif voice=='hat':
            y = np.diff(rng.standard_normal(n+1))*np.exp(-49*t)*env
        elif voice=='bass':
            y = (.7*np.sin(p)+.21*np.sin(2*p)+.09*np.sin(3*p))*env
        else:
            y = (.75*np.sin(p+.6*np.sin(2*p)*np.exp(-4*t))+.16*np.sin(2.002*p)+.09*np.sin(3*p))*env
        out[idx] += gain*y
    for bar in range(16):
        a = bar*4
        c = chords[style][bar%4]
        for pitch in c[1:]:
            note(a-.45,5.4,pitch,.085,'pad')
        for t in ([0,2.5] if style==0 else [0,1.5,2,3.5]):
            note(a+t,2 if t==0 else 1.1,c[0],.21,'bass')
        for i in range(8):
            if (i+bar)%5==0 or (style==0 and i%2): continue
            note(a+i/2+(i%2)*.026,1.58,c[lead[(i+bar//4)%8]]+12,
                 .084 if i%2 else .114)
        if bar>=4:
            note(a+.75,2,c[lead[bar%8]]+24,.061)
            if bar%2: note(a+2.5,1.85,c[2]+24,.042)
        if bar not in (7,15):
            for i in ([0,2] if style!=1 else [0,1,2,3]):
                note(a+i,.62,0,.18,'kick')
            for i in range(8):
                note(a+i/2,.19,0,.021 if i%2 else .012,'hat')
            for i in (1,3):
                note(a+i,.31,0,.058,'hat')
    # Circular reflections keep the reverb continuous over the loop point.
    out += .18*np.roll(out,round(.75*beat*RATE))+.09*np.roll(out,round(1.5*beat*RATE))
    out = .75*np.tanh(1.38*out)
    subprocess.run(['ffmpeg','-v','error','-y','-f','f32le','-ar',str(RATE),'-ac','1',
                    '-i','-','-c:a','libvorbis','-q:a','6',str(ROOT/(name+'.ogg'))],
                   input=out.astype('<f4').tobytes(),check=True)
