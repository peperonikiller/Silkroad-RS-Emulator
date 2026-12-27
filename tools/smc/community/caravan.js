// Banner coordinates. The merchants walk on the far side of the railing.
(() => {
    const ivory="#fff9e8", ink="#090704", gold="#ffc14a", shade="#b2a48c";
    const posts=[[342,515],[428,496],[563,454],[693,407],[829,379],[967,373],
        [1102,391],[1224,429],[1348,477],[1457,508],[1557,523]];
    function deck(x){
        const i=Math.max(1,posts.findIndex(([u])=>u>=x));
        if(x>=1557)return 523;
        if(x<342)return 515;
        const [a,y]=posts[i-1], [b,z]=posts[i];
        const [p,l]=posts[i-2]||posts[0], [q,r]=posts[i+1]||posts.at(-1);
        const t=(x-a)/(b-a), s=1-t;
        return y+(z-y)*t*t*(3-2*t)+t*s*(b-a)*(s*(z-l)/(b-p)-t*(r-y)/(q-a));
    }
    const rail=new Path2D();
    for(const [x,y] of posts){
        rail.rect(x-7,y-38,14,40);
        rail.moveTo(x+7,y-43);
        rail.arc(x,y-43,7,0,Math.PI*2);
    }
    // Keep the original ink of the front handrail visible through the procession.
    const bars=new Path2D();
    for(const h of [29,11]){
        bars.moveTo(342,deck(342)-h);
        for(let x=346;x<=1557;x+=4)bars.lineTo(x,deck(x)-h);
    }
    const shapes=new Map();
    function paint(c,seconds){
        const wave=Math.sin, tau=2*Math.PI;
        function draw(d,stroke=ivory,w=2.3,fill=ink){
            if(!shapes.has(d))shapes.set(d,new Path2D(d));
            const path=shapes.get(d);
            if(fill){c.fillStyle=fill;c.fill(path)}
            if(stroke){c.strokeStyle=stroke;c.lineWidth=w;c.stroke(path)}
        }
        function line(color,w,...xy){
            c.beginPath();c.moveTo(xy[0],xy[1]);
            for(let i=2;i<xy.length;i+=2)c.lineTo(xy[i],xy[i+1]);
            c.lineWidth=w;c.strokeStyle=color;c.stroke();
        }
        function glow(x,y){
            const g=c.createRadialGradient(x,y,1,x,y,28);
            g.addColorStop(0,"#ffcd69ac");g.addColorStop(.32,"#ffa10b56");g.addColorStop(1,"#ffb31a00");
            c.fillStyle=g;c.fillRect(x-28,y-28,56,56);
        }
        function place(x){
            if(x<267||x>1630)return false;
            c.save();c.translate(x,deck(x));
            c.globalAlpha=Math.min(1,Math.max(0,(x-353)/150),Math.max(0,(1558-x)/134));
            return true;
        }
        // Planted feet move backwards relative to the body. Swing feet clear the slope.
        function hoof(x,offset,cycle,stride,lift){
            const f=cycle-Math.floor(cycle), u=Math.max(0,(f-.6)/.4);
            const dx=offset+stride*(.3-f+u*u*(3-2*u));
            return [dx,deck(x+dx)-deck(x)-2-lift*wave(Math.PI*u)];
        }
        function trader(x,cycle,lamp){
            if(!place(x))return;
            const phase=cycle*tau, sway=wave(phase), bob=-1.6*wave(2*phase);
            for(const side of [-1,1]){
                const [u,v]=hoof(x,0,cycle+(side>0?.5:0),50,9);
                const knee=(u+1)*.5+4+Math.max(0,-v)*.33;
                line(side<0?shade:ivory,4.1,-2,-35+bob,knee,-19+bob,u,v,u+5,v);
            }
            c.translate(0,bob);
            // Traveller in a split coat, conical straw hat and trailing scarf.
            line(shade,4,1,-59,-4,-47,-6+11*sway,-39);
            draw("M-5 -68 Q-9 -79 2 -80 Q9 -80 9 -73 L11 -69 L8 -68 L7 -64 L2 -64 L2 -60 L-7 -61 Z");
            draw("M-8 -63 Q-1 -66 5 -60 L8 -42 L13 -25 L2 -26 L-2 -33 L-6 -24 L-21 -26 Q-12 -41 -13 -51 Z");
            draw("M-11 -48 L5 -51 M-9 -45 L5 -48",gold,2,null);
            draw("M-18 -74 Q-6 -81 -3 -88 Q5 -82 17 -77 Q0 -73 -18 -74Z",ivory,2.1);
            draw("M-15 -75 Q0 -72 16 -77",gold,2.6,null);
            c.save();c.translate(-5,-62);c.rotate(.12*wave(phase*1.5));
            draw("M10 -1 Q0 4 -9 0 Q-21 -3 -33 6 Q-25 -6 -12 -5 L3 -5Z",null,0,gold);c.restore();
            if(lamp){
                line(ivory,3.7,0,-58,8,-47,20,-51);
                line(gold,2,18,-48,22,-65,34,-65);
                c.save();c.translate(33,-65);c.rotate(.17*sway);
                line(gold,1.5,0,0,0,7);glow(0,14);
                draw("M-4 7 H4 Q9 13 4 21 H-4 Q-9 13 -4 7Z",gold,2,"#fff3be");
                line(gold,2,0,22,0,28);c.restore();
            }else{
                draw("M-12 -59 L-22 -61 L-25 -43 L-14 -41 Z",gold);
                line(ivory,4,-3,-58,0,-48,7-10*sway,-40);
            }
            c.restore();
        }
        // Attach the lead to the nodding halter and let it sag between travellers.
        function leadRope(x,cycle,end,height){
            if(x<300||x>1520)return;
            const phase=cycle*tau;
            const a=Math.atan((deck(x+37)-deck(x-37))/74)*.72;
            const b=.57*a+.045*wave(phase);
            const u=x+39*Math.cos(a)+45*Math.cos(b)+36*Math.sin(b);
            const v=deck(x)-69+1.8*wave(2*phase)+39*Math.sin(a)+45*Math.sin(b)-36*Math.cos(b);
            c.save();
            c.globalAlpha=.8*Math.max(0,Math.min(1,(x-353)/150,(1558-end)/134));
            c.beginPath();c.moveTo(u,v);
            c.quadraticCurveTo((u+end)/2,(v+height)/2+22+3*wave(phase),end,height);
            c.lineWidth=1.8;c.strokeStyle=gold;c.stroke();c.restore();
        }
        function camel(x,cycle,style){
            if(!place(x))return;
            const phase=tau*cycle, bob=1.8*wave(2*phase), nod=wave(phase);
            const tilt=Math.atan((deck(x+37)-deck(x-37))/74)*.72;
            for(const far of [true,false]){
                for(const dir of [-1,1]){
                    const joint=dir*37,hip=-64+bob+joint*Math.sin(tilt);
                    const [u,v]=hoof(x,joint,cycle+(far?.5:0)+(dir>0?.16:0),76,10);
                    const knee=.58*joint+.42*u+(dir===1?2:-8);
                    const ankle=.2*knee+.8*u-3;
                    const col=far?shade:ivory;
                    line(col,far?4:5,joint,hip,knee,hip*.54+v*.46);
                    line(col,far?2.6:3.4,knee,hip*.54+v*.46,ankle,v-10,u,v,u+7,v);
                }
            }
            c.translate(0,-69+bob);c.rotate(tilt);
            c.save();c.translate(-45,-4);c.rotate(.19*nod);
            draw("M0 0 Q-11 13 -8 30 L-12 38",ivory,2,null);c.restore();
            draw("M-44 14 Q-56 -8 -38 -17 Q-25 -49 -13 -33 L-3 -23 Q12 -49 24 -30 L39 -12 Q54 -9 50 6 L43 19 L34 21 L26 11 Q3 21 -23 13 L-30 23 L-42 21 Z");
            // Curving neck, ears, halter and soft muzzle.
            c.save();c.translate(39,0);c.rotate(-.43*tilt+.045*nod);
            draw("M-5 -12 Q12 -2 16 -30 Q16 -46 23 -49 L20 -58 L28 -52 Q35 -55 41 -48 L53 -44 Q57 -35 48 -35 L35 -35 Q34 -12 23 3 Q13 17 1 13",ivory,2.5);
            draw("M18 -37 Q27 -33 35 -34 L43 -45 M45 -45 L45 -36 L40 -28",gold,2,null);
            line(ivory,2.6,33,-45,34,-45);c.restore();
            c.save();c.rotate(.024*wave(phase+.6));
            draw("M-35 -17 Q-7 -11 30 -18 L27 9 L4 18 L-31 8Z",gold,2.7,"#231908");
            draw("M-28 -11 L-26 4 L4 12 L22 5 L23 -11 M-20 12 L-20 17 M-5 16 L-5 21 M12 16 L12 21",gold,1.9,null);
            if(style){
                draw("M-29 -17 L-32 -38 L-4 -41 L-2 -19 Z M0 -18 L1 -35 L25 -34 L27 -19 Z",ivory,2);
                draw("M-23 -39 L-20 -17 M-14 -39 L-12 -19 M9 -34 L10 -19 M19 -34 L19 -18",gold,2.8,null);
            }else{
                draw("M-27 -31 Q-24 -40 -11 -37 H16 Q28 -37 23 -25 L19 -15 H-26 Z");
                draw("M-22 -34 L-18 -17 M13 -36 L12 -16 M-15 -35 L7 -18 L-9 -18 L7 -35",gold,2,null);
            }
            draw("M-6 -5 L2 -12 L10 -5 L2 4 Z",gold,2,gold);c.restore();c.restore();
        }
        c.clearRect(0,0,1939,811);
        c.lineJoin="round";c.lineCap="round";
        const distance=seconds*38;
        // Leave a gap between groups so the skyline opens up between crossings.
        const lead=1180+distance%1420;
        for(const x of [lead-1420,lead]){
            leadRope(x-162,distance/76+.23,x-6,deck(x)-47);
            leadRope(x-345,distance/76+.62,x-195,deck(x-162)-71);
            trader(x,distance/50,true);
            camel(x-162,distance/76+.23,true);
            camel(x-345,distance/76+.62,false);
            trader(x-455,distance/50+.31,false);
            trader(x-519,distance/50+.73,false);
        }
        c.save();c.globalCompositeOperation="destination-out";
        c.fillStyle="#000";c.fill(rail);c.strokeStyle="#000";c.lineWidth=2.6;c.stroke(bars);c.restore();
    }
    class BridgeCaravan extends HTMLElement {
        connectedCallback(){
            const canvas=document.createElement("canvas");
            canvas.width=1939;canvas.height=811;
            this.replaceChildren(canvas);
            const ctx=canvas.getContext("2d");
            if(!ctx)return;
            const reduced=matchMedia("(prefers-reduced-motion: reduce)");
            let frame=0, elapsed=0, last=0, visible=false;
            const tick=now=>{
                if(now-last>=1000/30-1){
                    if(last)elapsed+=Math.min(now-last,100);
                    last=now;paint(ctx,elapsed/1000);
                }
                frame=requestAnimationFrame(tick);
            };
            function refresh(){
                cancelAnimationFrame(frame);last=0;
                if(reduced.matches||document.documentElement.classList.contains("noMotion"))paint(ctx,0);
                else if(visible&&!document.hidden)frame=requestAnimationFrame(tick);
            }
            const observer=new IntersectionObserver(([entry])=>{visible=entry.isIntersecting;refresh()});
            observer.observe(this);
            reduced.addEventListener("change",refresh);
            document.addEventListener("visibilitychange",refresh);
            this.stop=()=>{
                observer.disconnect();visible=false;cancelAnimationFrame(frame);
                reduced.removeEventListener("change",refresh);
                document.removeEventListener("visibilitychange",refresh);
            };
            paint(ctx,0);
        }
        disconnectedCallback(){this.stop?.()}
    }
    if(window.IntersectionObserver&&window.customElements)customElements.define("bridge-caravan",BridgeCaravan);
})();
