tag @s add hl.e.shulker
tellraw @s [{"text":"\ud83d\udd13 Unlocked: ","color":"gold","bold":true},{"text":"Shulker shell","color":"yellow"},{"text":" - you can buy it in /shop now. Your unlocks: ","color":"gray"},{"text":"/trigger unlocks","color":"aqua","click_event":{"action":"run_command","command":"/trigger unlocks"}}]
playsound minecraft:entity.player.levelup player @s ~ ~ ~ 0.6 1.4
