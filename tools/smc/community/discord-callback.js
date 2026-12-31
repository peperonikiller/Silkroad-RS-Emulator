// Complete on a same-origin request so the normal Strict session cookie is never relaxed.
(async()=>{
    const q=new URLSearchParams(location.search);
    history.replaceState(null,"","/community/discord/callback");
    const info=document.querySelector("p");
    try{
        const response=await fetch("/community/discord/finish",{method:"POST",redirect:"error",mode:"same-origin",
            // Match the portal after removing the private query string from the URL.
            referrerPolicy:"same-origin",
            headers:{"Content-Type":"application/json"},body:JSON.stringify({state:q.get("state"),code:q.get("code")})});
        const result=await response.json();
        if(response.ok&&result.ok){location.replace("/#account");return}
        info.textContent=result.error||"Could not complete sign-in.";
    }catch{info.textContent="Discord sign-in could not finish. Please return to RustyRoad and try again."}
})();
