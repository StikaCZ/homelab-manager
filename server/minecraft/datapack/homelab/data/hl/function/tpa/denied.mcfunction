scoreboard players reset @s hl.req
scoreboard players set @s hl.timer 0
tellraw @s [{"selector":"@a[tag=hl.to]","color":"aqua"},{"text":" said no to your teleport. You weren't charged.","color":"gray"}]
tellraw @a[tag=hl.to] {"text":"Request denied.","color":"gray"}
