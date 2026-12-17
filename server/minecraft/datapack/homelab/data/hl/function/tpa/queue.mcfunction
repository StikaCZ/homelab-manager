# The helper checks they can pay, takes the money and teleports them (within a second or two).
scoreboard players reset @s hl.req
scoreboard players set @s hl.timer 0
data modify storage hl:bank queue append value {kind:"tp"}
data modify storage hl:bank queue[-1].uuid set from entity @s UUID
execute if entity @s[tag=hl.here] run data modify storage hl:bank queue[-1].kind set value "here"
tag @s remove hl.here
data modify storage hl:bank queue[-1].to set from entity @a[tag=hl.to,limit=1] UUID
tellraw @a[tag=hl.to] {"text":"Accepted.","color":"green"}
