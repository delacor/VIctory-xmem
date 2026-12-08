# Optional command-list worker limit

The automatic count uses up to ten available logical CPUs. The game reads the
override when it starts the list workers. Both settings menus let players
select an explicit count or restore Auto. Pipeline preparation has its own setting.

On the Ryzen 7 3700X and RX 7800 XT, the same `bc2d3ff5` test build ran the
120-second Series X porch replay with Fedora Wine, 1080p FSR 3.1.6 Quality,
RT and frame generation off. With the pipeline cache populated and ten
pipeline workers in both runs, ten versus four list workers gave 25.72
versus 25.93 world FPS and 18.0 versus 18.0 FPS 1% lows. Summed runnable
delay across the list workers went from 52.1 to 13.1 ms per world frame
over seconds 25–110. The matched draw band scored 27.69 versus 27.72 FPS.
Both kernel logs were clear. The earlier, partly warmed comparison had
different first-use pipeline miss counts. Auto is the suggested starting point.

The same system repeated the full 120-second replay on a build based on
e18a55b5, with identical settings within and across each pair apart from
the worker count. All sampled world pipeline queues were empty and all
kernel GPU logs were clear.

| Order | Actual FPS | 1% low FPS | Summed list runnable ms/frame |
| --- | ---: | ---: | ---: |
| 10 then 4 | 27.56 → 27.88 | 19.1 → 19.0 | 45.83 → 11.32 |
| 4 then 10 | 27.48 → 26.46 | 17.8 → 17.4 | 12.21 → 46.52 |

Four workers reduced runnable delay in both orders. The FPS difference
varied with draw counts and graphics clock speeds. The best replay
reached 31.0 FPS in its fastest ten seconds and 19.0 FPS in its slowest
ten seconds. [Run results](https://github.com/lobomfz/VIctory-xmem/pull/739#issuecomment-7540192604)
