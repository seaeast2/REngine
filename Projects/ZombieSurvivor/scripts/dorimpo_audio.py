"""Short original Dorimpo sound effects. Standard-library DSP, mono 16-bit PCM."""
from io import BytesIO
from math import exp, sin, cos, sqrt, tanh, tau
from random import Random
from struct import pack
import wave

RATE = 32000
# Duration, relative peak. Frequent close sounds are quieter than warning sounds.
SOUNDS = {
    "footstep": (.27, .32), "action": (.36, .43), "pump": (.98, .46),
    "hit": (.37, .59), "growl": (.92, .48), "radio": (.76, .35),
    "splash": (.64, .42), "alarm": (.86, .43),
}


def render(name):
    length, peak = SOUNDS[name]
    samples = [0.] * round(RATE * length)
    rng = Random("dorimpo/"+name)

    def pulse(start, hz, amp, decay, end=None, attack=.001):
        """A damped resonance with optional pitch glide, times in seconds."""
        begin = round(start * RATE)
        phase = 0.
        for i in range(begin, min(len(samples),begin+round(decay*RATE*8))):
            t = (i-begin)/RATE
            freq = hz if end is None else end + (hz-end)*exp(-3*t/decay)
            phase += tau * freq / RATE
            samples[i] += min(1,t/attack)*amp*exp(-t/decay)*sin(phase)

    def air(start, hz, q, amp, decay, attack=.002):
        """Shape noise with a resonant band pass. q controls the bandwidth."""
        angle = tau * hz / RATE
        alpha = sin(angle)/(2*q)
        b = alpha / (1 + alpha)
        a1, a2 = 2*cos(angle)/(1+alpha), (1-alpha)/(1+alpha)
        y1 = y2 = x1 = x2 = 0.
        begin = round(start*RATE)
        for i in range(begin,min(len(samples),begin+round(decay*RATE*7))):
            x = rng.uniform(-1,1)
            y = b*(x-x2) + a1*y1 - a2*y2
            x1,x2,y1,y2 = x,x1,y,y1
            t = (i-begin)/RATE
            samples[i] += y*amp*exp(-t/decay)*min(1,t/attack)

    if name == "footstep":
        # Heel, rubber toe roll and a few particles on wet concrete.
        pulse(0,169,.44,.039,77)
        air(0,330,.63,2.1,.046)
        air(.012,1600,.6,.55,.034)
        air(.069,540,.81,1.42,.039,.008)
        for _ in range(15):
            air(rng.uniform(.057,.15),rng.uniform(1900,6100),2,.24,.006)
    elif name == "action":
        # A spring return followed by two inharmonic metal detents.
        air(0,810,.68,.65,.047)
        for at,gain in ((.006,1.),(.091,.81),(.122,.29)):
            air(at,3200,1.4,.72*gain,.01)
            for hz,amp,damp in [(315,.36,.026),(1037,.19,.037),(1680,.13,.044),(3210,.06,.046)]:
                pulse(at,hz,gain*amp,damp,attack=.0004)
    elif name == "pump":
        # A relay closes, an uneven rotor accelerates, then the pipe resonates.
        pulse(.003,175,.49,.06,76)
        air(.007,1150,.76,.96,.072)
        air(.097,344,.82,1.03,.49,.14)
        phase = 0.
        for i in range(len(samples)):
            t = i/RATE
            phase += tau*(19 + 28*(1-exp(-t*9)) + .8*sin(17*t))/RATE
            motor = .26*sin(phase)+.17*sin(phase*2)+.06*sin(phase*5)
            samples[i] += motor*min(t*7,1)*(.73+.27*cos(phase*.25))
        for i in range(10):
            air(.146+.079*i,700,2,.52,.016)
    elif name == "hit":
        pulse(0,215,.71,.078,59)
        air(0,201,.82,2,.095)
        air(.003,1300,.76,1.51,.025)
        air(.046,740,1,.93,.048)
    elif name == "growl":
        # Irregular pulses excite three moving vocal formants and a breath layer.
        air(0,670,.77,1.28,.57,.19)
        phase = 0.
        for i in range(len(samples)):
            t = i/RATE
            f = 77+13*sin(5.6*t)+3*sin(37*t)-11*t+rng.uniform(-3.,3.)
            phase += tau*f/RATE
            envelope = min(1,t*5.5)*(.68+.22*sin(21*t)+.1*cos(61*t))
            voiced = (.58*sin(phase)+.43*sin(2*phase)+.3*sin(.5*phase)+
                      .39*sin(5*phase+sin(20*t))+.15*sin(11*phase+.8*sin(31*t)))
            samples[i] += envelope*tanh(1.9*voiced)
    elif name == "radio":
        # Brief squelch opening, two harbour call tones and a paper cone crackle.
        for at in (0,.573):
            air(at,2430,.65,.8,.058)
            air(at,920,3,.5,.042)
        air(.03,3100,1.5,.16,.54)
        for i,hz in enumerate((614,819)):
            at = .097 + .19*i
            pulse(at,hz,.25,.125,attack=.017)
            pulse(at,hz*2,.068,.081,attack=.01)
        for _ in range(12):
            air(rng.uniform(0,.65),rng.uniform(900,5400),2,.25,.004)
    elif name == "splash":
        air(0,350,.65,2.4,.109,.013)
        air(.016,2190,.73,.93,.142,.022)
        air(.058,5100,.89,.61,.121,.032)
        for _ in range(98):
            start = rng.random()**2*.49
            hz = rng.uniform(420,2930)
            pulse(start,hz,rng.uniform(.035,.14),rng.uniform(.005,.023),hz*1.37)
    elif name == "alarm":
        for i in range(3):
            at = .006+i*.255
            pulse(at,982,.53,.091,attack=.004)
            pulse(at,988,.22,.085,attack=.006)
            pulse(at,1964,.17,.071,attack=.005)
            pulse(at,2946,.069,.034)
            air(at,1400,1.2,.13,.02)

    # A few early reflections soften transients. The final taper avoids clicks
    # even when playback ends during the pumping or growling sound.
    tail = .105 if name in {"pump","growl"} else .028
    for i in range(len(samples)-1,-1,-1):
        for offset, gain in ((427,.103),(827,.055),(1319,.042)):
            if i>=offset:
                samples[i] += gain*samples[i-offset]
        samples[i] = tanh(samples[i])*min(1,(len(samples)-1-i)/(RATE*tail))
    scale = peak*32767/max(map(abs,samples))
    pcm = [round(x*scale) for x in samples]
    rms = sqrt(sum(s*s for s in pcm)/len(pcm))/32767
    assert 0 < len(pcm) <= RATE and .012 < rms < .4 and pcm[0] == pcm[-1] == 0
    data = BytesIO()
    with wave.open(data,"wb") as stream:
        stream.setparams((1,2,RATE,len(pcm),"NONE","not compressed"))
        stream.writeframes(pack(f"<{len(pcm)}h",*pcm))
    return data.getvalue()
