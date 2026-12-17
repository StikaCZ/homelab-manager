# /trigger home: the helper checks the price, takes the money and teleports you (a second or two).
scoreboard players set @s home 0
data modify storage hl:bank queue append value {kind:"home"}
data modify storage hl:bank queue[-1].uuid set from entity @s UUID
tellraw @s [{"text":"Teleporting home","color":"yellow"},{"text":" ($","color":"gray"},{"score":{"name":"#homecost","objective":"hl.paid"},"color":"gray"},{"text":")...","color":"gray"}]
