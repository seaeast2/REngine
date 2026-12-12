# 새벽의 신호탑

정전된 항구에서 45초 안에 신호 세 개를 되살리는 1인칭 탐험 게임이다. W 키로 북쪽 부두를 따라가며 순찰 중인 붉은 구체를 피한다. 첫 번째 신호를 얻으면 방벽이 열린다. 녹색 출구에 도달하면 복구 결과가 표시되며 R 키로 다시 시도한다.

## 확인할 플레이

시작한 뒤 첫 번째 신호에서 방벽이 사라지고 세 번째 신호를 얻어야 탈출할 수 있다. 60Hz로 4초간 직진하는 시나리오에서 세 신호와 출구를 순서대로 통과해야 한다.

```rengine
{
  "title": "새벽의 신호탑",
  "template": "first_person",
  "goals": 3,
  "operations": [
    {"op":"set","path":"/time_limit","value":45},
    {"op":"set","path":"/background","value":"#456383"},
    {"op":"add","collection":"actors","value":{"id":"lock","kind":"solid","pos":[0,1.35,-6.8],"size":[8,2.7,0.24],"color":"#306aa0"}},
    {"op":"add","collection":"actors","value":{"id":"patrol","kind":"hazard","shape":"sphere","pos":[-3,0.7,-12],"size":[1.2,1.2,1.2],"path":[[3,0.7,-12]],"speed":2.5,"color":"#ff4538"}},
    {"op":"add","collection":"prefabs","value":{"id":"light","kind":"prop","size":[0.42,0.07,0.22],"color":"#ffb858"}},
    {"op":"scatter_path","id":"west","prefab":"light","points":[[-2.8,0.08,0],[-2.8,0.08,-19]],"spacing":1.8},
    {"op":"scatter_path","id":"east","prefab":"light","points":[[2.8,0.08,0],[2.8,0.08,-19]],"spacing":1.8},
    {"op":"append","path":"/rules","value":{"on":"start","actions":[{"op":"message","text":"신호탑을 복구하고 초록색 출구로 이동하세요"}]}},
    {"op":"append","path":"/rules","value":{"on":"goal","source":"relay-1","once":true,"actions":[{"op":"hide","target":"lock"},{"op":"message","text":"첫 번째 신호 수신  ·  방벽 해제"}]}},
    {"op":"append","path":"/rules","value":{"on":"goal","source":"relay-2","actions":[{"op":"message","text":"두 번째 신호 수신  ·  붉은 구체를 피하세요"}]}},
    {"op":"append","path":"/rules","value":{"on":"goal","source":"relay-3","actions":[{"op":"message","text":"모든 신호 복구  ·  출구가 열렸습니다"}]}},
    {"op":"add","collection":"ui","value":{"id":"meter","rect":[0.03,0.045,0.32,0.08],"text":"신호   {goals} / {total}      체력   {health}","font_size":23,"background":"#091932e8","color":"#9ffbde"}},
    {"op":"add","collection":"ui","value":{"id":"clock","rect":[0.825,0.045,0.145,0.08],"text":"남은 시간   {time}","font_size":21}},
    {"op":"add","collection":"ui","value":{"id":"guide","rect":[0.24,0.87,0.52,0.075],"text":"{message}","font_size":21}},
    {"op":"set","path":"/replay/expect","value":["start","goal:relay-1","goal:relay-2","goal:relay-3","exit:gate","won"]},
    {"op":"add","collection":"scenarios","value":{"id":"first-signal","goals":1,"absent":["lock"],"present":["relay-2"],"widgets":["meter","clock","guide"],"replay":{"steps":[{"input":{"start":true}},{"ticks":65,"input":{"y":1}}],"expect":["start","goal:relay-1"],"phase":"playing"}}},
    {"op":"add","collection":"scenarios","value":{"id":"timeout-and-retry","goals":0,"present":["lock","relay-1"],"replay":{"steps":[{"input":{"start":true}},{"ticks":2700},{"input":{"retry":true}}],"expect":["start","timer","lost","start"],"phase":"playing"}}}
  ]
}
```
