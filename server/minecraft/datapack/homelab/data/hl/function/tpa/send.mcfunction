scoreboard players set @s hl.timer 1200
execute store result storage hl:tpa id int 1 run scoreboard players get @s hl.id
execute unless entity @s[tag=hl.here] run tellraw @s [{"text":"Request sent to ","color":"yellow"},{"selector":"@a[tag=hl.to]","color":"aqua"},{"text":". You pay $","color":"yellow"},{"score":{"name":"#cost","objective":"hl.paid"},"color":"yellow"},{"text":" if they accept (60 seconds).","color":"yellow"}]
execute if entity @s[tag=hl.here] run tellraw @s [{"text":"Request sent to ","color":"yellow"},{"selector":"@a[tag=hl.to]","color":"aqua"},{"text":". You pay $","color":"yellow"},{"score":{"name":"#herecost","objective":"hl.paid"},"color":"yellow"},{"text":" if they accept (60 seconds).","color":"yellow"}]
function hl:tpa/send_m with storage hl:tpa
execute as @a[tag=hl.to] at @s run playsound minecraft:block.note_block.pling player @s ~ ~ ~ 1 1.5
