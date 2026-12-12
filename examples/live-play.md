# Cyan Lane

Live Play를 시험하는 예제다. 오른쪽 아래 PLAY 버튼으로 시작한다. 청록색 캐릭터로 노란 빛을 수집한 뒤 초록색 출구에 도착하면 승리한다. 버튼 글자색을 배경과 비슷하게 설정해 가독성 문제를 찾고 같은 위치를 클릭해도 여전히 진행되는지 검사할 수 있다.

```rengine
{
  "title":"Cyan Lane", "template":"topdown","goals":1,"operations":[
    {"op":"add","collection":"ui","value":{"id":"header","phase":"title","rect":[0.22,0.25,0.56,0.14],"text":"CYAN LANE  /  Collect the light. Reach the exit.","font_size":26,"color":"#ffffff","background":"#182436"}},
    {"op":"add","collection":"ui","value":{"id":"play","phase":"title","rect":[0.68,0.66,0.23,0.11],"text":"PLAY","action":"start","font_size":28,"color":"#48b7ad","background":"#43e1d0"}},
    {"op":"add","collection":"ui","value":{"id":"help","phase":"playing","rect":[0.25,0.05,0.50,0.08],"text":"Collect the yellow light  /  Find the green exit  >","font_size":20}}
  ]
}
```
