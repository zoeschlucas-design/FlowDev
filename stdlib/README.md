# Source libraries for Flow 0.1

Run these commands from the project root or the extracted SDK folder with Flow on PATH. Each output filename must be new.

```sh
flow compose stdlib/demos/gauge.flow stdlib/FlowCore.flow -o gauge.flow
flow gauge.flow
flow compose stdlib/demos/trajectory.flow stdlib/FlowPhysics.flow -o trajectory.flow
flow build trajectory.flow
flowvm trajectory.flowb
flow --collections compose stdlib/demos/statistics.flow stdlib/FlowCore.flow stdlib/FlowMath.flow -o statistics.flow
flow --collections statistics.flow
```

The first argument is the application. Supply 1 to 128 definition-only .flow libraries in explicit order. The compiler parses each input, appends the libraries after the application with newline boundaries, checks the entire program and writes ordinary Flow source. The combined size limit is 8 MiB. All names share one scope and duplicate definitions fail. The resulting file works without the original files. Semantic errors point into the combined text. No module syntax, namespace, automatic lookup, new runtime permission or hidden dependency is introduced. Library-dependent demo fragments need composition before running or checking in an editor.

## FlowCore

Whole-number functions `core minimum` and `core maximum` accept two values. `core clamp` and `core contains` accept a sample followed by two inclusive endpoints in either order. The gauge demo prints false and 100 for a reading of 125.

## FlowMath

Include FlowCore and use the collections profile. Pass a list of whole numbers to `math total`, `math mean` or `math spread`. The demo prints 18, 4.5 and 11. Empty lists have zero total and spread. An empty mean reports F3002. Checked intermediates can overflow (F3001) and means requiring rounding report F3004.

## FlowPhysics

Use consistent units and Decimal arguments. For constant acceleration in one dimension, `physics velocity` and `physics displacement` take initial signed velocity, acceleration and elapsed time. `physics position` accepts the initial coordinate before these three arguments. `physics kinetic energy` takes mass and speed. The caller supplies physically meaningful inputs. Flow checks each arithmetic step, including precision. The trajectory demo assumes no drag or ground contact and prints height, velocity and kinetic energy for a two-kilogram object over three seconds.
