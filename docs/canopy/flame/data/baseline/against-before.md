# before against baseline

| Scenario | Metric | before (range, n) | baseline (range, n) | Change % | Above noise |
|---|---|---|---|---|---|
| memory-launch | total MB | 52.00 (52 to 52, 3) | 57.00 (57 to 57, 3) | +9.6 | yes |
| memory-launch | app MB | 39.67 (39 to 40, 3) | 45.00 (45 to 45, 3) | +13.4 | yes |
| memory-launch | app dirty MB | 45.00 (45 to 45, 3) | 53.33 (53 to 54, 3) | +18.5 | yes |
| memory-launch | core MB | 10.00 (10 to 10, 3) | 10.00 (10 to 10, 3) | +0.0 | no |
| memory-launch | app CPU % | 0.07 (0.0 to 0.1, 3) | 0.10 (0.1 to 0.1, 3) | +50.0 | no (noisy metric) |
| memory-launch | wakeups/s | 19.67 (19.4 to 19.9, 3) | 27.97 (27.3 to 28.6, 3) | +42.2 | no (noisy metric) |
| memory-launch | draws/s | 0.00 (0.0 to 0.0, 3) | 0.03 (0.0 to 0.1, 3) | n/a | no |
| memory-launch | app Minstr/s | 1.13 (1.13 to 1.14, 3) | 1.29 (1.27 to 1.32, 3) | +13.5 | yes |
| memory-launch | all Minstr/s | 2.00 (2.0 to 2.0, 3) | 2.20 (2.2 to 2.2, 3) | +10.0 | yes |
| memory-scene-home | total MB | 89.67 (87 to 91, 3) | 75.33 (73 to 77, 3) | -16.0 | yes |
| memory-scene-home | app MB | 76.00 (73 to 78, 3) | 55.67 (54 to 57, 3) | -26.8 | yes |
| memory-scene-home | app dirty MB | 85.33 (82 to 87, 3) | 67.67 (66 to 69, 3) | -20.7 | yes |
| memory-scene-home | core MB | 11.33 (11 to 12, 3) | 11.33 (11 to 12, 3) | +0.0 | no |
| memory-scene-home | app CPU % | 8.57 (7.7 to 9.1, 3) | 0.57 (0.5 to 0.6, 3) | -93.4 | no (noisy metric) |
| memory-scene-home | wakeups/s | 73.57 (71.9 to 75.7, 3) | 29.17 (28.7 to 30.1, 3) | -60.4 | no (noisy metric) |
| memory-scene-home | draws/s | 10.13 (10.1 to 10.2, 3) | 0.17 (0.1 to 0.2, 3) | -98.4 | yes |
| memory-scene-home | app Minstr/s | 126.70 (126.47 to 127.13, 3) | 7.10 (5.99 to 7.69, 3) | -94.4 | yes |
| memory-scene-home | all Minstr/s | 132.23 (132.0 to 132.7, 3) | 12.43 (11.3 to 13.1, 3) | -90.6 | yes |
| pan-zoom-ten-panes | total MB | 94.50 (93 to 96, 4) | 101.67 (99 to 103, 3) | +7.6 | yes |
| pan-zoom-ten-panes | app MB | 84.75 (82 to 86, 4) | 87.00 (84 to 89, 3) | +2.7 | no |
| pan-zoom-ten-panes | app dirty MB | 97.00 (96 to 98, 4) | 105.00 (102 to 107, 3) | +8.2 | yes |
| pan-zoom-ten-panes | core MB | 11.00 (11 to 11, 4) | 13.00 (13 to 13, 3) | +18.2 | yes |
| pan-zoom-ten-panes | app CPU % | 41.60 (41.2 to 42.0, 4) | 44.13 (43.9 to 44.3, 3) | +6.1 | no (noisy metric) |
| pan-zoom-ten-panes | wakeups/s | 133.53 (132.7 to 134.1, 4) | 143.73 (142.8 to 144.3, 3) | +7.6 | no (noisy metric) |
| pan-zoom-ten-panes | draws/s | 90.17 (88.6 to 91.9, 4) | 90.40 (89.4 to 91.3, 3) | +0.2 | no |
| pan-zoom-ten-panes | app Minstr/s | 2356.79 (2330.98 to 2400.91, 4) | 2106.60 (2085.9 to 2120.06, 3) | -10.6 | yes |
| pan-zoom-ten-panes | all Minstr/s | 2359.32 (2333.5 to 2403.4, 4) | 2109.07 (2088.4 to 2122.5, 3) | -10.6 | yes |
| pan-zoom-ten-panes | app Minstr/frame | 26.15 (25.48 to 27.1, 4) | 23.30 (23.22 to 23.36, 3) | -10.9 | yes |
| ten-idle-shells | total MB | 60.00 (60 to 60, 3) | 72.67 (70 to 76, 3) | +21.1 | yes |
| ten-idle-shells | app MB | 42.00 (42 to 42, 3) | 51.33 (50 to 52, 3) | +22.2 | yes |
| ten-idle-shells | app dirty MB | 52.00 (52 to 52, 3) | 62.67 (61 to 64, 3) | +20.5 | yes |
| ten-idle-shells | core MB | 15.67 (15 to 16, 3) | 15.67 (15 to 16, 3) | +0.0 | no |
| ten-idle-shells | app CPU % | 0.10 (0.1 to 0.1, 3) | 0.10 (0.1 to 0.1, 3) | +0.0 | no (noisy metric) |
| ten-idle-shells | wakeups/s | 19.63 (19.4 to 19.9, 3) | 28.17 (28.0 to 28.5, 3) | +43.5 | no (noisy metric) |
| ten-idle-shells | draws/s | 0.00 (0.0 to 0.0, 3) | 0.00 (0.0 to 0.0, 3) | n/a | no |
| ten-idle-shells | app Minstr/s | 1.20 (1.19 to 1.21, 3) | 1.29 (1.28 to 1.29, 3) | +6.9 | yes |
| ten-idle-shells | all Minstr/s | 6.77 (6.3 to 7.4, 3) | 6.63 (6.6 to 6.7, 3) | -2.0 | no |
| ten-shells-one-spinner | total MB | 85.33 (85 to 86, 3) | 94.33 (93 to 95, 3) | +10.5 | yes |
| ten-shells-one-spinner | app MB | 67.33 (67 to 68, 3) | 77.00 (75 to 78, 3) | +14.4 | yes |
| ten-shells-one-spinner | app dirty MB | 78.00 (78 to 78, 3) | 88.67 (87 to 90, 3) | +13.7 | yes |
| ten-shells-one-spinner | core MB | 16.00 (16 to 16, 3) | 16.00 (16 to 16, 3) | +0.0 | no |
| ten-shells-one-spinner | app CPU % | 10.10 (9.9 to 10.3, 3) | 13.17 (12.8 to 13.8, 3) | +30.4 | no (noisy metric) |
| ten-shells-one-spinner | wakeups/s | 84.23 (82.4 to 86.3, 3) | 91.30 (88.8 to 94.2, 3) | +8.4 | no (noisy metric) |
| ten-shells-one-spinner | draws/s | 11.50 (11.5 to 11.5, 3) | 11.57 (11.4 to 11.8, 3) | +0.6 | no |
| ten-shells-one-spinner | app Minstr/s | 153.80 (151.85 to 154.8, 3) | 213.49 (210.12 to 218.93, 3) | +38.8 | yes |
| ten-shells-one-spinner | all Minstr/s | 161.83 (159.6 to 163.7, 3) | 220.83 (217.4 to 226.4, 3) | +36.5 | yes |
| ten-shells-one-spinner | app Minstr/frame | 13.37 (13.2 to 13.46, 3) | 18.45 (18.38 to 18.55, 3) | +38.0 | yes |
| all-idle | total MB | 63.33 (63 to 64, 3) | 76.33 (71 to 85, 3) | +20.5 | no (noisy metric) |
| all-idle | app MB | 42.00 (42 to 42, 3) | 47.67 (47 to 49, 3) | +13.5 | no (noisy metric) |
| all-idle | app dirty MB | 49.00 (49 to 49, 3) | 58.67 (58 to 60, 3) | +19.7 | no (noisy metric) |
| all-idle | core MB | 14.00 (14 to 14, 3) | 14.00 (14 to 14, 3) | +0.0 | no (noisy metric) |
| all-idle | app CPU % | 0.43 (0.4 to 0.5, 3) | 1.23 (1.0 to 1.4, 3) | +184.6 | no (noisy metric) |
| all-idle | wakeups/s | 34.03 (31.5 to 38.7, 3) | 43.07 (42.9 to 43.2, 3) | +26.5 | no (noisy metric) |
| all-idle | draws/s | 0.50 (0.5 to 0.5, 3) | 2.20 (1.6 to 2.5, 3) | +340.0 | no (noisy metric) |
| all-idle | app Minstr/s | 28.50 (26.17 to 32.15, 3) | 53.84 (47.32 to 58.37, 3) | +88.9 | no (noisy metric) |
| all-idle | all Minstr/s | 43.47 (40.5 to 47.1, 3) | 66.73 (60.6 to 70.1, 3) | +53.5 | no (noisy metric) |

Only in one build: memory-browser

Only in one build: memory-closed

Only in one build: memory-history

Only in one build: memory-scene

Only in one build: memory-still

Only in one build: memory-zoomed

Only in one build: spinners

Only in one build: spinners+stream

Only in one build: spinners+title

Only in one build: spinners+tui

Discarded: none
