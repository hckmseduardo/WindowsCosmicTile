# CosmicTile v0.2.25 for Windows

- Enabling tiling eases managed windows from their current rectangles into the computed tile frames over about 0.7 seconds. Turning tiling off eases them back toward the saved frames. Windows with client-area animation turned off in Windows skip the motion.
- While windows are tiled, a click-through overlay draws a rounded outline around each display's cluster and a bridge across facing edges that are close together. Other apps' windows stay rectangular; DWM still composites each HWND as a box.
